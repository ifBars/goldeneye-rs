//! Phones as touch controllers.
//!
//! [`PhoneServer`] listens on one private network address, serves a single
//! authored page and accepts controller input from phones that know the join
//! code. It is a native extension (see `docs/phone-controllers.md`): the host
//! starts it only on request. The page holds no game data, and a phone can
//! send nothing but controller state and the size of the picture it wants.
mod address;
mod http;
mod lobby;
mod outbox;
mod protocol;
mod qr;
mod server;
mod video;

pub use address::{allowed, local_address};
pub use lobby::{MAX_PHONES, PhonePad};
pub use protocol::{Button, PadState, Screen};
pub use qr::QrCode;
pub use server::{DEFAULT_PORT, PhoneServer};
pub use video::{Frame, MAX_VIEW_SIDE};
