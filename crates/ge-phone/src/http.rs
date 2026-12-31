//! The few HTTP requests the server answers.
use anyhow::{Result, bail, ensure};
use std::{
    io::{Read, Write},
    net::TcpStream,
    time::{Duration, Instant},
};

const MAX_HEAD: usize = 8 * 1024;
const MAX_HEADERS: usize = 64;
const HEAD_TIME: Duration = Duration::from_secs(5);
const PAGE: &str = include_str!("page.html");

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Page,
    /// A WebSocket upgrade, with its key.
    Controller {
        key: String,
    },
    /// Answered with this status line.
    Rejected(&'static str),
}

/// Reads one request head within a size and time limit.
pub(crate) fn read_head(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let start = Instant::now();
    let mut head = Vec::new();
    let mut chunk = [0; 1024];
    while !head.windows(4).any(|end| end == b"\r\n\r\n") {
        let left = HEAD_TIME.saturating_sub(start.elapsed());
        ensure!(!left.is_zero(), "request took too long");
        stream.set_read_timeout(Some(left))?;
        let read = stream.read(&mut chunk)?;
        ensure!(read > 0, "connection closed before a request");
        head.extend_from_slice(&chunk[..read]);
        ensure!(head.len() <= MAX_HEAD, "request head is too large");
    }
    Ok(head)
}

/// `host` is the only accepted `Host`, and the controller socket also needs
/// the matching `Origin`. Another website open on a phone or on this computer
/// can therefore not reach the server, even by pointing its own name here.
pub(crate) fn parse(head: &[u8], host: &str) -> Result<Request> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut request = httparse::Request::new(&mut headers);
    let httparse::Status::Complete(length) = request.parse(head)? else {
        bail!("incomplete request");
    };
    let header = |name: &str| {
        request
            .headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .and_then(|header| std::str::from_utf8(header.value).ok())
    };
    if header("host") != Some(host) {
        return Ok(Request::Rejected("421 Misdirected Request"));
    }
    if request.method != Some("GET") {
        return Ok(Request::Rejected("405 Method Not Allowed"));
    }
    match request.path {
        Some("/") => Ok(Request::Page),
        Some("/controller") => {
            let own_page = header("origin").and_then(|origin| origin.strip_prefix("http://"));
            let upgrade = header("upgrade").is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
            match header("sec-websocket-key") {
                _ if own_page != Some(host) => Ok(Request::Rejected("403 Forbidden")),
                // Frames wait for the answer, so nothing may follow the head.
                Some(key)
                    if upgrade
                        && header("sec-websocket-version") == Some("13")
                        && length == head.len() =>
                {
                    Ok(Request::Controller { key: key.into() })
                }
                _ => Ok(Request::Rejected("400 Bad Request")),
            }
        }
        _ => Ok(Request::Rejected("404 Not Found")),
    }
}

pub(crate) fn send_page(stream: &mut TcpStream, host: &str) -> std::io::Result<()> {
    let length = PAGE.len();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {length}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; \
         script-src 'unsafe-inline'; connect-src ws://{host}; base-uri 'none'; form-action 'none'; \
         frame-ancestors 'none'\r\nConnection: close\r\n\r\n"
    )?;
    stream.write_all(PAGE.as_bytes())
}

pub(crate) fn send_rejection(stream: &mut TcpStream, status: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

pub(crate) fn send_upgrade(stream: &mut TcpStream, key: &str) -> std::io::Result<()> {
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    write!(
        stream,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    )
}

#[cfg(test)]
#[path = "tests/http.rs"]
mod tests;
