//! Serves the controller page without the game and prints what phones send.
//!
//! `cargo run -p ge-phone --example serve -- [ADDRESS] [mission|menu]`
use anyhow::Result;
use ge_phone::{DEFAULT_PORT, PhoneServer, Screen, local_address};
use std::{thread, time::Duration};

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let address = match arguments.next() {
        Some(address) => address.parse()?,
        None => local_address()?,
    };
    let server = PhoneServer::start(address, DEFAULT_PORT)?;
    if arguments.next().as_deref() != Some("menu") {
        server.show(Screen::Mission);
    }
    println!("{} code {}", server.url(), server.code());
    let mut last = Vec::new();
    loop {
        let pads = server.read();
        if pads != last {
            println!("{pads:?}");
            last = pads;
        }
        thread::sleep(Duration::from_millis(8));
    }
}
