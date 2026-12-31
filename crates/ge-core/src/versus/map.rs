/// Multiplayer levels offered for split screen: the free-for-all versions of
/// maps whose geometry, collision and spawn points all load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VersusMap {
    Facility,
    Railyard,
    StatuePark,
    Archives,
}

impl VersusMap {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Facility => "Facility",
            Self::Railyard => "Railyard",
            Self::StatuePark => "Statue Park",
            Self::Archives => "Archives",
        }
    }

    /// The level's resource hash.
    pub const fn level(self) -> u32 {
        match self {
            Self::Facility => 0x01a2_000d,
            Self::Railyard => 0x01a2_0008,
            Self::StatuePark => 0x01a2_0003,
            Self::Archives => 0x01a2_0009,
        }
    }
}
