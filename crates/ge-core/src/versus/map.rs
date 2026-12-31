/// The original's split-screen maps, by their names in its menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersusMap {
    Archives,
    Memorial,
    Nightclub,
    Station,
    Facility,
    Industrial,
    Docks,
    Outpost,
    Sewer,
    Jungle,
}

impl VersusMap {
    /// In the original menu's order.
    pub const ALL: [Self; 10] = [
        Self::Archives,
        Self::Memorial,
        Self::Nightclub,
        Self::Station,
        Self::Facility,
        Self::Industrial,
        Self::Docks,
        Self::Outpost,
        Self::Sewer,
        Self::Jungle,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Archives => "Archives",
            Self::Memorial => "Memorial",
            Self::Nightclub => "Nightclub",
            Self::Station => "Station",
            Self::Facility => "Facility",
            Self::Industrial => "Industrial",
            Self::Docks => "Docks",
            Self::Outpost => "Outpost",
            Self::Sewer => "Sewer",
            Self::Jungle => "Jungle",
        }
    }

    /// The resource hash of the level Conflict and You Only Live Twice share.
    /// [`super::MatchSetup::level`] knows the one exception.
    pub const fn level(self) -> u32 {
        match self {
            Self::Archives => 0x01a2_0009,
            Self::Memorial => 0x01a2_0003,
            Self::Nightclub => 0x01a2_0001,
            Self::Station => 0x01a2_0008,
            Self::Facility => 0x01a2_000d,
            Self::Industrial => 0x01a2_002a,
            Self::Docks => 0x01a2_0029,
            Self::Outpost => 0x01a2_0026,
            Self::Sewer => 0x01a2_000f,
            Self::Jungle => 0x01a2_002f,
        }
    }

    /// The map's own level for Golden Gun.
    pub const fn golden_gun_level(self) -> u32 {
        match self {
            Self::Archives => 0x01a2_000a,
            Self::Memorial => 0x01a2_0004,
            Self::Nightclub => 0x01a2_0002,
            Self::Station => 0x01a2_0006,
            Self::Facility => 0x01a2_000e,
            Self::Industrial => 0x01a2_0034,
            Self::Docks => 0x01a2_002d,
            Self::Outpost => 0x01a2_0033,
            Self::Sewer => 0x01a2_0010,
            Self::Jungle => 0x01a2_0030,
        }
    }
}
