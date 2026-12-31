//! Serves the controller page without the game and prints what phones send.
//! A phone sees a moving test picture where its player's view would be.
//!
//! `cargo run -p ge-phone --example serve -- [ADDRESS] [mission|menu|ended|continue]`
use anyhow::Result;
use ge_phone::{DEFAULT_PORT, Frame, PhoneServer, Screen, local_address};
use std::{
    thread,
    time::{Duration, Instant},
};

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let address = match arguments.next() {
        Some(address) => address.parse()?,
        None => local_address()?,
    };
    let server = PhoneServer::start(address, DEFAULT_PORT)?;
    server.show(match arguments.next().as_deref() {
        Some("menu") => Screen::Menu,
        Some("ended") => Screen::Ended,
        Some("continue") => Screen::Continue,
        _ => Screen::Mission,
    });
    println!("{} code {}", server.url(), server.code());
    let start = Instant::now();
    let mut last = Vec::new();
    loop {
        let pads = server.read();
        if pads != last {
            println!("{pads:?}");
            last = pads;
        }
        for pad in &last {
            if let Some(size) = server.wanted_view(pad.id) {
                server.send_view(pad.id, test_picture(size, start.elapsed()));
            }
        }
        thread::sleep(Duration::from_millis(8));
    }
}

/// A checkerboard that slides one square a second under a sweeping bar.
fn test_picture(size: [u32; 2], elapsed: Duration) -> Frame {
    let [width, height] = size;
    let shift = (elapsed.as_secs_f32() * 64.) as u32;
    let bar = shift * 8 % width;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let light = ((x + shift) / 64 + y / 64).is_multiple_of(2);
            let shade = if light { 150 } else { 70 };
            let red = if x.abs_diff(bar) < 4 { 255 } else { shade };
            pixels.extend([red, shade, (y * 255 / height) as u8, 255]);
        }
    }
    Frame {
        size,
        pixels,
        bgra: false,
    }
}
