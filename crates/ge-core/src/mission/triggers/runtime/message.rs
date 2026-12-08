/// A trigger message token. Handlers compare only the low halfword; the raw
/// word is kept for forwarding and for the exact no-send comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Message(u32);

impl Message {
    /// A trigger whose own message equals this exact word sends nothing.
    pub const NO_SEND_RAW: u32 = 0x4108_0000;

    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }
    pub const fn raw(self) -> u32 {
        self.0
    }
    pub const fn code(self) -> u16 {
        self.0 as u16
    }
    pub const fn is_no_send(self) -> bool {
        self.0 == Self::NO_SEND_RAW
    }
}

/// Low-halfword message codes with reconstructed base or kind effects.
pub mod code {
    /// Default handler activates; base handler may mark a pending send.
    pub const ACTIVATE: u16 = 0x00;
    /// 3..=0xc store `code - 3` in the variant byte.
    pub const SELECT_FIRST: u16 = 0x03;
    pub const SELECT_LAST: u16 = 0x0c;
    pub const FLAG_10: u16 = 0x10;
    pub const FLAG_11: u16 = 0x11;
    /// Sets header DISABLED. CommonBe hides its hint; Generic plays variant +20.
    pub const DISABLE: u16 = 0x21;
    /// Clears header DISABLED. CommonBe shows its hint; Generic plays variant +10.
    pub const ENABLE: u16 = 0x22;
    pub const ATTACHED_CLEAR: u16 = 0x76;
    pub const ATTACHED_SET: u16 = 0x77;
    pub const HEADER_400_SET: u16 = 0x9a;
    pub const HEADER_400_CLEAR: u16 = 0x9b;
}

/// Result of an update or message handler. Raw values beyond 3 behave like
/// `Keep` in the dispatcher but are preserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    /// 0: deactivate if active, then mark dead (own updates only).
    Kill,
    /// 1: deactivate if active.
    Deactivate,
    /// 2: activate if neither active nor dead.
    Activate,
    /// 3: no change.
    Keep,
    Other(u32),
}

impl Response {
    pub fn from_raw(raw: u32) -> Self {
        match raw {
            0 => Self::Kill,
            1 => Self::Deactivate,
            2 => Self::Activate,
            3 => Self::Keep,
            other => Self::Other(other),
        }
    }

    pub fn raw(self) -> u32 {
        match self {
            Self::Kill => 0,
            Self::Deactivate => 1,
            Self::Activate => 2,
            Self::Keep => 3,
            Self::Other(raw) => raw,
        }
    }

    /// The common default message result: code 0 activates, others keep.
    pub fn default_for(message: Message) -> Self {
        if message.code() == code::ACTIVATE {
            Self::Activate
        } else {
            Self::Keep
        }
    }
}
