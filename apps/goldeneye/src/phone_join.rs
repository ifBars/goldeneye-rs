//! The phone server beside the native window, and the panel that tells a
//! player how to join. See `docs/phone-controllers.md`.
use crate::{
    frontend::{Assets, BLUE, WHITE},
    gameplay_input::{devices::ChannelFrame, phone::Phones},
    menu::view::sprite,
};
use anyhow::Result;
use ge_phone::{Frame, PhoneServer, QrCode, Screen};
use ge_render::frontend::Layer;
use std::net::Ipv4Addr;

/// The original menus' 640x480 canvas.
const PANEL: [f32; 4] = [70., 70., 500., 340.];
/// Module size on that canvas. The border around the code is four modules.
const CODE_SIDE: f32 = 220.;
const QUIET: f32 = 4.;

pub struct PhoneJoin {
    server: PhoneServer,
    qr: QrCode,
    phones: Phones,
    /// The player's own choice, until the next phone joins. Without one the
    /// panel shows while no phone is connected.
    shown: Option<bool>,
    connected: usize,
}

impl PhoneJoin {
    pub fn start(address: Option<Ipv4Addr>) -> Result<Self> {
        let address = match address {
            Some(address) => address,
            None => ge_phone::local_address()?,
        };
        let server = PhoneServer::start(address, ge_phone::DEFAULT_PORT)?;
        eprintln!(
            "phones on this Wi-Fi can join at {} with code {}",
            server.url(),
            server.code()
        );
        Ok(Self {
            qr: server.qr_code()?,
            server,
            phones: Phones::default(),
            shown: None,
            connected: 0,
        })
    }

    /// Adds the phones to the pumped gamepads. Call once per pump.
    pub fn pump(&mut self, frame: &mut ChannelFrame, focused: bool, mission: bool) {
        self.server.show(if mission {
            Screen::Mission
        } else {
            Screen::Menu
        });
        let pads = self.server.read();
        self.count(pads.iter().filter(|pad| pad.connected).count());
        self.phones.plug_in(&pads, frame, focused);
    }

    /// The picture size a phone is ready for, if it shows its player's view.
    pub fn wanted_view(&self, id: u32) -> Option<[u32; 2]> {
        self.server.wanted_view(id)
    }

    pub fn send_view(&self, id: u32, size: [u32; 2], pixels: Vec<u8>, format: wgpu::TextureFormat) {
        let bgra = matches!(
            format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        self.server.send_view(id, Frame { size, pixels, bgra });
    }

    /// A joining phone puts the panel away, also after F8 opened it.
    fn count(&mut self, connected: usize) {
        if connected > self.connected {
            self.shown = None;
        }
        self.connected = connected;
    }

    pub fn toggle(&mut self) {
        self.shown = Some(!self.visible());
    }

    fn visible(&self) -> bool {
        self.shown.unwrap_or(self.connected == 0)
    }

    /// The join panel, or nothing while it is hidden.
    pub fn layers(&self, assets: &Assets) -> Vec<Layer> {
        let mut out = Vec::new();
        if !self.visible() {
            return out;
        }
        sprite(&mut out, 0, PANEL, [0., 0.03, 0.04, 0.96]);
        code_layers(&mut out, &self.qr, [90., 130.]);
        let mut text = |line: &str, x, y, height, color| {
            assets.text(&mut out, line, x, y, height, color);
        };
        text("Use a phone as a controller", 90., 88., 24., WHITE);
        let address = self.server.url();
        text("Point its camera at the code.", 330., 134., 15., BLUE);
        text("Or open this address:", 330., 180., 15., BLUE);
        text(&address, 330., 202., 15., WHITE);
        text("and enter:", 330., 230., 15., BLUE);
        text(self.server.code(), 330., 252., 34., WHITE);
        text("Same Wi-Fi as this PC.", 330., 300., 15., BLUE);
        text("This closes when a", 330., 326., 15., BLUE);
        text("phone joins, or with F8.", 330., 344., 15., BLUE);
        text(
            "Page won't open? Allow the game in Windows Firewall.",
            90.,
            372.,
            14.,
            BLUE,
        );
        out
    }
}

/// Dark modules on a light square, as scanners expect.
fn code_layers(out: &mut Vec<Layer>, qr: &QrCode, [x, y]: [f32; 2]) {
    sprite(out, 0, [x, y, CODE_SIDE, CODE_SIDE], [1.; 4]);
    let module = CODE_SIDE / (qr.size() as f32 + 2. * QUIET);
    for (column, row, length) in qr.dark_runs() {
        let rect = [
            x + (column as f32 + QUIET) * module,
            y + (row as f32 + QUIET) * module,
            length as f32 * module,
            module,
        ];
        sprite(out, 0, rect, [0., 0., 0., 1.]);
    }
}

#[cfg(test)]
#[path = "tests/phone_join.rs"]
mod tests;
