use super::*;

const HOST: &str = "192.168.1.5:47007";

fn upgrade(extra: &str) -> String {
    format!(
        "GET /controller HTTP/1.1\r\nHost: {HOST}\r\nUpgrade: websocket\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: abc\r\n{extra}\r\n"
    )
}

fn answer(head: &str) -> Request {
    parse(head.as_bytes(), HOST).unwrap()
}

#[test]
fn the_page_and_its_own_socket_are_served() {
    assert_eq!(
        answer(&format!("GET / HTTP/1.1\r\nhost: {HOST}\r\n\r\n")),
        Request::Page
    );
    assert_eq!(
        answer(&upgrade(&format!("Origin: http://{HOST}\r\n"))),
        Request::Controller { key: "abc".into() }
    );
}

#[test]
fn other_websites_cannot_reach_the_server() {
    assert_eq!(
        answer("GET / HTTP/1.1\r\nHost: rebound.example:47007\r\n\r\n"),
        Request::Rejected("421 Misdirected Request")
    );
    assert_eq!(
        answer("GET / HTTP/1.1\r\n\r\n"),
        Request::Rejected("421 Misdirected Request")
    );
    for origin in ["", "Origin: http://other.example\r\n", "Origin: null\r\n"] {
        assert_eq!(
            answer(&upgrade(origin)),
            Request::Rejected("403 Forbidden"),
            "{origin}"
        );
    }
}

#[test]
fn unusable_requests_are_rejected() {
    let request = |line: &str| answer(&format!("{line} HTTP/1.1\r\nHost: {HOST}\r\n\r\n"));
    assert_eq!(
        request("POST /"),
        Request::Rejected("405 Method Not Allowed")
    );
    assert_eq!(request("GET /../x"), Request::Rejected("404 Not Found"));
    let origin = format!("Origin: http://{HOST}\r\n");
    let early_frame = upgrade(&origin) + "x";
    let old_version = upgrade(&origin).replace("Version: 13", "Version: 8");
    for head in [early_frame, old_version] {
        assert_eq!(answer(&head), Request::Rejected("400 Bad Request"));
    }
    assert!(parse(b"GET /", HOST).is_err());
    assert!(parse(b"\0\0\r\n\r\n", HOST).is_err());
}

#[test]
fn the_page_loads_nothing_from_elsewhere() {
    for marker in ["src=", "href=", "url(", "@import", "https://"] {
        assert!(!PAGE.contains(marker), "{marker}");
    }
}
