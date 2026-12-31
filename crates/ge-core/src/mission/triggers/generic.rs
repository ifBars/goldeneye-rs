//! Fresh generic-trigger post-common state. The caller supplies the
//! flag's value; no later update, event or owner method runs here. Host f32 precision for
//! nonzero inputs remains unverified against the original PPC runtime.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    radius_bits: u32,
    radius_squared_bits: u32,
    resource_reference: u32,
    mode_bytes: Option<[u8; 2]>,
}

impl State {
    /// Source first rounds signed i32 to f32, then multiplies by f32 0.1.
    /// A row that names a flag has unknown mode bytes until `complete`.
    pub fn from_serialized(radius_raw: u32, resource_raw: u32) -> Self {
        let radius = super::numeric::signed_tenths(radius_raw);
        let radius_squared_bits = if radius == 0.0 {
            f32::MAX.to_bits()
        } else {
            (radius * radius).to_bits()
        };
        let resource_reference = super::numeric::reference(resource_raw, 0x4200);
        let valid_resource = resource_reference != 0;
        Self {
            radius_bits: radius.to_bits(),
            radius_squared_bits,
            resource_reference,
            mode_bytes: if valid_resource { None } else { Some([0, 0]) },
        }
    }

    pub fn radius_bits(self) -> u32 {
        self.radius_bits
    }
    pub fn radius_squared_bits(self) -> u32 {
        self.radius_squared_bits
    }
    pub fn resource_reference(self) -> u32 {
        self.resource_reference
    }
    pub fn mode_bytes(self) -> Option<[u8; 2]> {
        self.mode_bytes
    }
    /// Stores the flag's tens and ones digits, and returns the header with the
    /// disabled bit the flag remembers: 10 enabled, 20 disabled. Any other
    /// value keeps the level's own setting.
    pub(super) fn complete(&mut self, flag: u32, header: u32) -> u32 {
        const DISABLED: u32 = super::runtime::flags::header::DISABLED;
        let ones = flag % 10;
        let tens = flag - ones;
        self.mode_bytes = Some([tens as u8, ones as u8]);
        match tens {
            10 => header & !DISABLED,
            20 => header | DISABLED,
            _ => header,
        }
    }
    pub(crate) fn store_mode_bytes(&mut self, mode: [u8; 2]) {
        self.mode_bytes = Some(mode);
    }
    pub fn requires_resource_provider(self) -> bool {
        self.mode_bytes.is_none()
    }
}
