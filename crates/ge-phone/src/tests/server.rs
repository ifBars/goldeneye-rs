use super::*;
use std::io::{Read, Write};
use tungstenite::client::IntoClientRequest;

type Phone = WebSocket<TcpStream>;

fn server() -> PhoneServer {
    PhoneServer::start(Ipv4Addr::LOCALHOST, 0).unwrap()
}

fn connect(server: &PhoneServer) -> Phone {
    let host = &server.shared.host;
    let stream = TcpStream::connect(host).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut request = format!("ws://{host}/controller")
        .into_client_request()
        .unwrap();
    let origin = format!("http://{host}").parse().unwrap();
    request.headers_mut().insert("Origin", origin);
    tungstenite::client(request, stream).unwrap().0
}

fn text(phone: &mut Phone) -> String {
    phone.read().unwrap().into_text().unwrap().to_string()
}

fn join(server: &PhoneServer) -> Phone {
    let mut phone = connect(server);
    let code = server.code();
    phone
        .send(format!(r#"{{"code":"{code}"}}"#).into())
        .unwrap();
    assert!(text(&mut phone).contains("joined"));
    assert_eq!(text(&mut phone), r#"{"type":"screen","screen":"menu"}"#);
    phone
}

fn state(buttons: u16) -> Message {
    let mut bytes = vec![0; 15];
    bytes[0] = 1;
    bytes[1..3].copy_from_slice(&buttons.to_le_bytes());
    bytes.into()
}

/// Waits for another thread's effect, with a bound that only a hang reaches.
fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < Duration::from_secs(10), "{what}");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_phone_joins_plays_and_leaves() {
    let server = server();
    assert_eq!(server.code().len(), 6);
    assert!(server.qr_code().unwrap().size() > 20);
    let mut phone = join(&server);
    phone.send(state(1)).unwrap();
    eventually("the press arrives", || {
        server.read().iter().any(|pad| pad.state.buttons == 1)
    });
    server.show(Screen::Mission);
    assert_eq!(text(&mut phone), r#"{"type":"screen","screen":"mission"}"#);
    phone.close(None).unwrap();
    while phone.read().is_ok() {}
    eventually("the phone is marked away", || {
        server.read().iter().all(|pad| !pad.connected)
    });
}

#[test]
fn a_wrong_code_is_refused_and_closed() {
    let server = server();
    let mut phone = connect(&server);
    phone.send(r#"{"code":"nope"}"#.into()).unwrap();
    assert_eq!(text(&mut phone), r#"{"type":"refused","reason":"code"}"#);
    while phone.read().is_ok() {}
    assert!(server.read().is_empty());
}

#[test]
fn unexpected_messages_end_the_connection() {
    let server = server();
    for message in [state(1), "not json".into(), "x".repeat(300).into()] {
        let mut phone = connect(&server);
        phone.send(message).unwrap();
        assert!(phone.read().is_err(), "before joining");
    }
    let mut phone = join(&server);
    phone.send(vec![1u8, 2].into()).unwrap();
    assert!(phone.read().is_err(), "malformed controls");
}

#[test]
fn the_page_is_served_over_http() {
    let server = server();
    let get = |request: String| {
        let mut stream = TcpStream::connect(&server.shared.host).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    };
    let host = &server.shared.host;
    let page = get(format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n"));
    assert!(page.starts_with("HTTP/1.1 200 OK"));
    assert!(page.contains(&format!("connect-src ws://{host};")));
    assert!(page.ends_with("</html>\n"));
    let other = get("GET / HTTP/1.1\r\nHost: elsewhere\r\n\r\n".into());
    assert!(other.starts_with("HTTP/1.1 421"));
}

#[test]
fn stopping_ends_open_connections() {
    let server = server();
    let mut phone = join(&server);
    drop(server);
    while phone.read().is_ok() {}
}

#[test]
fn public_addresses_and_busy_ports() {
    assert!(PhoneServer::start(Ipv4Addr::new(8, 8, 8, 8), 0).is_err());
    assert!(PhoneServer::start(Ipv4Addr::UNSPECIFIED, 0).is_err());
    let first = server();
    let port = first.shared.host.rsplit_once(':').unwrap().1;
    let second = PhoneServer::start(Ipv4Addr::LOCALHOST, port.parse().unwrap()).unwrap();
    assert_ne!(first.url(), second.url());
}

#[test]
fn a_phone_receives_the_view_it_asked_for() {
    let server = server();
    let mut phone = join(&server);
    phone.send(state(0)).unwrap();
    let id = server.read()[0].id;
    assert_eq!(server.wanted_view(id), None, "not asked yet");
    phone.send(vec![3u8, 0x80, 2, 0x40, 1].into()).unwrap();
    eventually("the size arrives", || {
        server.wanted_view(id) == Some([640, 320])
    });
    let frame = || Frame {
        size: [640, 320],
        pixels: (0..640 * 320 * 4u32)
            .map(|n| ((n * 31) >> 7) as u8)
            .collect(),
        bgra: true,
    };
    for _ in 0..2 {
        server.send_view(id, frame());
        let picture = phone.read().unwrap().into_data();
        assert!(picture.starts_with(&[0xff, 0xd8]));
    }
    assert_eq!(server.wanted_view(id), None, "two are not shown yet");
    // A message between pictures stays whole.
    server.show(Screen::Mission);
    assert_eq!(text(&mut phone), r#"{"type":"screen","screen":"mission"}"#);
    phone.send(vec![2u8].into()).unwrap();
    eventually("the next one is wanted", || {
        server.wanted_view(id).is_some()
    });
    phone.send(vec![3u8, 0, 0, 0, 0].into()).unwrap();
    eventually("the view is off", || server.wanted_view(id).is_none());
    assert_eq!(server.wanted_view(id + 1), None);
}
