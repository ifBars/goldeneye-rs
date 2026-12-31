use super::*;

#[test]
fn only_private_ipv4_addresses_are_allowed() {
    for address in [
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.20",
        "169.254.3.4",
        "127.0.0.1",
    ] {
        assert!(allowed(address.parse().unwrap()), "{address}");
    }
    for address in [
        "8.8.8.8",
        "172.32.0.1",
        "100.64.0.1",
        "0.0.0.0",
        "255.255.255.255",
    ] {
        assert!(!allowed(address.parse().unwrap()), "{address}");
    }
}

#[test]
fn peers_outside_the_home_network_are_refused() {
    let peer = |text: &str| allowed_peer(text.parse().unwrap());
    assert_eq!(
        peer("192.168.1.20:5000"),
        Some(Ipv4Addr::new(192, 168, 1, 20))
    );
    assert_eq!(peer("203.0.113.5:5000"), None);
    assert_eq!(peer("[fe80::1]:5000"), None);
}
