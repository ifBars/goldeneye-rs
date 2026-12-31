/// Events one frame may carry. Later ones are counted and dropped.
pub const MAX_FRAME_EVENTS: usize = 64;

/// What happened. Weapon and item words are the game's own resource keys, so
/// the host can choose their sounds without gameplay knowing any.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cue {
    /// One discharged round. Push one per round, automatic fire included.
    Shot {
        weapon: u32,
    },
    /// The trigger was pulled on an empty magazine.
    DryFire {
        weapon: u32,
    },
    Reload {
        weapon: u32,
    },
    WeaponSwitch {
        weapon: u32,
    },
    /// A round struck the level.
    WorldHit,
    /// A round struck a player; the event's player is the one who was hit.
    PlayerHit,
    PlayerDeath,
    Respawn,
    Footstep {
        left: bool,
    },
    Land {
        hard: bool,
    },
    /// A gun was taken.
    Pickup {
        item: u32,
    },
    /// Only a gun's rounds were taken.
    PickupAmmunition {
        item: u32,
    },
    MatchStart,
    MatchEnd,
    /// One beat of the match clock flashing in its last seconds.
    MatchClock,
    /// The mission's background track from now on; zero is none.
    Music {
        sound: u32,
    },
    /// A sound the game data names itself, such as a trigger's.
    Resource {
        sound: u32,
    },
    /// Stops every voice still playing that resource.
    StopResource {
        sound: u32,
    },
}

/// One cue, who caused it and where.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundEvent {
    pub cue: Cue,
    /// The local player the sound belongs to.
    pub player: Option<u8>,
    /// World position. `None` plays at full level in the centre.
    pub at: Option<[f32; 3]>,
}

impl SoundEvent {
    /// A sound with no place: match announcements and interface sounds.
    pub fn everywhere(cue: Cue) -> Self {
        Self {
            cue,
            player: None,
            at: None,
        }
    }

    /// A sound a player makes at their own position.
    pub fn by_player(cue: Cue, player: u8, at: [f32; 3]) -> Self {
        Self {
            cue,
            player: Some(player),
            at: Some(at),
        }
    }

    /// A sound in the world that belongs to nobody.
    pub fn at(cue: Cue, at: [f32; 3]) -> Self {
        Self {
            cue,
            player: None,
            at: Some(at),
        }
    }
}

/// Bounded per-frame collection. Pushing never fails.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundQueue {
    events: Vec<SoundEvent>,
    dropped: u64,
}

impl SoundQueue {
    pub fn push(&mut self, event: SoundEvent) {
        if self.events.len() < MAX_FRAME_EVENTS {
            self.events.push(event);
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    pub fn take(&mut self) -> Vec<SoundEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}
