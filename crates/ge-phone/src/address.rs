//! Which addresses the server may use: private IPv4 networks only.
use anyhow::{Context, Result, ensure};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

/// Private, link-local and loopback IPv4 addresses. Everything else could be
/// reachable from outside the home network.
pub fn allowed(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_link_local() || address.is_loopback()
}

pub(crate) fn allowed_peer(peer: SocketAddr) -> Option<Ipv4Addr> {
    match peer.ip() {
        IpAddr::V4(address) if allowed(address) => Some(address),
        _ => None,
    }
}

/// This computer's address on the network its default route uses. Connecting a
/// UDP socket selects a route without sending anything; the target is a
/// reserved documentation address.
pub fn local_address() -> Result<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket
        .connect((Ipv4Addr::new(192, 0, 2, 1), 9))
        .context("this computer is not connected to a network")?;
    let IpAddr::V4(address) = socket.local_addr()?.ip() else {
        anyhow::bail!("no IPv4 network address");
    };
    ensure!(
        allowed(address) && !address.is_loopback(),
        "{address} is not a home network address; choose one with --phone-address"
    );
    Ok(address)
}

#[cfg(test)]
#[path = "tests/address.rs"]
mod tests;
