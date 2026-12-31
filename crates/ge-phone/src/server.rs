//! The listener and one thread per connection.
use crate::{
    address::{allowed, allowed_peer},
    http::{self, Request},
    lobby::{Lobby, PhonePad},
    outbox::{Duplex, Outbox},
    protocol::{Join, MAX_MESSAGE, PhoneMessage, Refusal, Screen, ServerMessage},
    qr::QrCode,
    video::{self, Frame},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fmt::Write as _,
    io::ErrorKind,
    net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpListener, TcpStream},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tungstenite::{
    Message, WebSocket,
    protocol::{Role, WebSocketConfig},
};

/// Fixed, so a firewall rule and a bookmarked page keep working.
pub const DEFAULT_PORT: u16 = 47007;
/// Tried in turn when the wanted port is busy.
const PORT_ATTEMPTS: u16 = 10;
const MAX_CONNECTIONS: usize = 16;
const ACCEPT_PAUSE: Duration = Duration::from_millis(20);
/// How often a connection looks for something to send while nothing arrives.
const READ_PAUSE: Duration = Duration::from_millis(50);
const WRITE_TIME: Duration = Duration::from_secs(2);
/// The page sends at least twice a second, so this phone is gone.
const SILENCE: Duration = Duration::from_secs(5);

struct Shared {
    /// The `Host` every request must name.
    host: String,
    lobby: Mutex<Lobby>,
    screen: Mutex<Screen>,
    stop: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Each critical section leaves its value usable, so a panicked connection
    // must not take the other phone's controls with it.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Serves the controller page until dropped.
pub struct PhoneServer {
    shared: Arc<Shared>,
    code: String,
    acceptor: Option<JoinHandle<()>>,
}

impl PhoneServer {
    /// Listens on `address` only, which must be private. A busy port moves on
    /// to the next few; port 0 lets the system choose.
    pub fn start(address: Ipv4Addr, port: u16) -> Result<Self> {
        ensure!(
            allowed(address),
            "{address} is not a home network address, so phones cannot join on it"
        );
        let listener = listen(address, port)?;
        listener.set_nonblocking(true)?;
        let host = listener.local_addr()?.to_string();
        let code = random_code()?;
        let shared = Arc::new(Shared {
            host,
            lobby: Mutex::new(Lobby::new(code.clone())),
            screen: Mutex::new(Screen::default()),
            stop: AtomicBool::new(false),
        });
        let acceptor = thread::Builder::new().name("phone-server".into()).spawn({
            let shared = shared.clone();
            move || accept(&listener, &shared)
        })?;
        Ok(Self {
            shared,
            code,
            acceptor: Some(acceptor),
        })
    }

    /// The address to type into a phone's browser.
    pub fn url(&self) -> String {
        format!("http://{}", self.shared.host)
    }

    /// The six digits the page asks for.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Opens the page and joins without typing. The code sits behind `#`,
    /// which browsers never put in a request.
    pub fn qr_code(&self) -> Result<QrCode> {
        QrCode::new(&format!("{}/#{}", self.url(), self.code))
    }

    /// The phones to read this frame. Call once per frame: a tap is reported
    /// to one call.
    pub fn read(&self) -> Vec<PhonePad> {
        lock(&self.shared.lobby).read(Instant::now())
    }

    /// The picture size this phone is ready for. `None` when it wants no
    /// picture, has left, or has not yet shown the last ones.
    pub fn wanted_view(&self, id: u32) -> Option<[u32; 2]> {
        lock(&self.shared.lobby).outbox(id)?.wanted()
    }

    /// Sends a player's view. Compression happens on the phone's own thread,
    /// and a newer picture replaces one still waiting.
    pub fn send_view(&self, id: u32, frame: Frame) {
        if let Some(outbox) = lock(&self.shared.lobby).outbox(id) {
            outbox.send_frame(frame);
        }
    }

    /// Chooses the controls the phones show.
    pub fn show(&self, screen: Screen) {
        *lock(&self.shared.screen) = screen;
    }
}

impl Drop for PhoneServer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(acceptor) = self.acceptor.take() {
            let _ = acceptor.join();
        }
    }
}

fn listen(address: Ipv4Addr, port: u16) -> Result<TcpListener> {
    let last = if port == 0 {
        0
    } else {
        port.saturating_add(PORT_ATTEMPTS - 1)
    };
    let mut result = Err(ErrorKind::AddrInUse.into());
    for port in port..=last {
        result = TcpListener::bind(SocketAddrV4::new(address, port));
        // Windows reports a port reserved by another program as denied.
        if !result.as_ref().is_err_and(|error| {
            matches!(
                error.kind(),
                ErrorKind::AddrInUse | ErrorKind::PermissionDenied
            )
        }) {
            break;
        }
    }
    result.with_context(|| format!("cannot listen on {address}:{port}"))
}

/// Six digits, uniformly.
fn random_code() -> Result<String> {
    const CODES: u32 = 1_000_000;
    loop {
        let value = getrandom::u32().context("no secure random source")?;
        if value < u32::MAX - u32::MAX % CODES {
            return Ok(format!("{:06}", value % CODES));
        }
    }
}

fn random_token() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).context("no secure random source")?;
    let mut token = String::with_capacity(32);
    for byte in bytes {
        write!(token, "{byte:02x}")?;
    }
    Ok(token)
}

struct Connection {
    /// A second handle, used to unblock the thread at shutdown.
    stream: TcpStream,
    thread: JoinHandle<()>,
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    let mut connections: Vec<Connection> = Vec::new();
    let mut next = 0;
    while !shared.stop.load(Ordering::Relaxed) {
        connections.retain(|connection| !connection.thread.is_finished());
        // A failed accept concerns one connection, not the listener.
        let Ok((stream, peer)) = listener.accept() else {
            thread::sleep(ACCEPT_PAUSE);
            continue;
        };
        let Some(address) = allowed_peer(peer) else {
            continue;
        };
        if connections.len() >= MAX_CONNECTIONS {
            continue;
        }
        let Ok(handle) = stream.try_clone() else {
            continue;
        };
        let id = next;
        next += 1;
        let worker = thread::Builder::new().name("phone".into()).spawn({
            let shared = shared.clone();
            move || {
                // An error only means this browser went away or misbehaved.
                let _ = serve(stream, address, id, &shared);
                lock(&shared.lobby).leave(id, Instant::now());
            }
        });
        if let Ok(thread) = worker {
            connections.push(Connection {
                stream: handle,
                thread,
            });
        }
    }
    for connection in connections {
        let _ = connection.stream.shutdown(Shutdown::Both);
        let _ = connection.thread.join();
    }
}

fn serve(mut stream: TcpStream, address: Ipv4Addr, id: u64, shared: &Shared) -> Result<()> {
    // Windows hands an accepted socket the listener's non-blocking mode.
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(WRITE_TIME))?;
    let head = http::read_head(&mut stream)?;
    match http::parse(&head, &shared.host)? {
        Request::Page => http::send_page(&mut stream, &shared.host)?,
        Request::Rejected(status) => http::send_rejection(&mut stream, status)?,
        Request::Controller { key } => {
            http::send_upgrade(&mut stream, &key)?;
            stream.set_read_timeout(Some(READ_PAUSE))?;
            let config = WebSocketConfig::default()
                .max_message_size(Some(MAX_MESSAGE))
                .max_frame_size(Some(MAX_MESSAGE));
            let outbox = Arc::new(Outbox::default());
            let writer = thread::Builder::new().name("phone-writer".into()).spawn({
                let (mut stream, outbox) = (stream.try_clone()?, outbox.clone());
                move || {
                    if outbox.write_to(&mut stream).is_err() {
                        // Ends the reader too.
                        let _ = stream.shutdown(Shutdown::Both);
                    }
                    // A frame must not wait for a phone that is gone.
                    outbox.close();
                }
            })?;
            let duplex = Duplex::new(stream, outbox.clone());
            let result = controller(
                WebSocket::from_raw_socket(duplex, Role::Server, Some(config)),
                address,
                id,
                shared,
                &outbox,
            );
            outbox.close();
            let _ = writer.join();
            result?;
        }
    }
    Ok(())
}

/// `None` when nothing arrived within the read pause.
fn receive(socket: &mut WebSocket<Duplex>) -> Result<Option<Message>> {
    match socket.read() {
        Ok(message) => Ok(Some(message)),
        Err(tungstenite::Error::Io(error))
            if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
        {
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

fn controller(
    mut socket: WebSocket<Duplex>,
    address: Ipv4Addr,
    id: u64,
    shared: &Shared,
    outbox: &Arc<Outbox>,
) -> Result<()> {
    let mut heard = Instant::now();
    let mut joined = false;
    let mut shown = None;
    while !shared.stop.load(Ordering::Relaxed) {
        if joined {
            let screen = *lock(&shared.screen);
            if shown != Some(screen) {
                socket.send(ServerMessage::Screen { screen }.text().into())?;
                shown = Some(screen);
            }
        }
        let Some(message) = receive(&mut socket)? else {
            ensure!(heard.elapsed() < SILENCE, "phone stopped sending");
            continue;
        };
        heard = Instant::now();
        match message {
            Message::Text(text) if !joined => {
                let join: Join = serde_json::from_str(&text)?;
                let token = random_token()?;
                let answer = lock(&shared.lobby).join(&join, id, address, token, heard);
                match answer {
                    Ok(token) => {
                        socket.send(ServerMessage::Joined { token: &token }.text().into())?;
                        lock(&shared.lobby).attach(id, outbox.clone());
                        joined = true;
                    }
                    Err(reason) => return refuse(socket, reason),
                }
            }
            Message::Binary(bytes) if joined => {
                match PhoneMessage::decode(&bytes).context("malformed controls")? {
                    PhoneMessage::State(state) => {
                        if !lock(&shared.lobby).update(id, state, heard) {
                            // The same phone joined again on a newer connection.
                            return Ok(());
                        }
                    }
                    PhoneMessage::Shown => outbox.shown(),
                    PhoneMessage::View(size) => outbox.set_view(video::fit(size)),
                }
            }
            Message::Ping(_) | Message::Pong(_) => {}
            Message::Close(_) => return Ok(()),
            _ => bail!("unexpected message"),
        }
    }
    Ok(())
}

fn refuse(mut socket: WebSocket<Duplex>, reason: Refusal) -> Result<()> {
    socket.send(ServerMessage::Refused { reason }.text().into())?;
    socket.close(None)?;
    // Wait for the browser's own close, so the refusal is not cut off.
    let start = Instant::now();
    while start.elapsed() < WRITE_TIME {
        receive(&mut socket)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/server.rs"]
mod tests;
