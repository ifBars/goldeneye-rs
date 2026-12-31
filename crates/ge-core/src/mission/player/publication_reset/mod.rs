//! The player's post-publication virtual (+13c, 80139d90) on the single-player
//! path: rebuild the inventory from the level's loadout code, reselect the
//! slots, drop every FP/TP animation node, then replay the actions.
//!
//! Effects go through [`Target`]; this module owns order, branching and the
//! resumable cursor. A pending provider stops the cursor where it is, and
//! reached effects are never replayed.
use anyhow::{Result, ensure};

pub use crate::mission::player::constructor::initializer_tail::Step;

pub const DEFAULT_WEAPON: u32 = 0x0200_0830;
/// Added by every single-player level code that 800c0030 handles.
pub const LEVEL_GADGET: u32 = 0x0200_0551;
/// Interface dirty bit stored after the level grants.
pub const GRANT_DIRTY: u32 = 0x20;
/// Interface dirty bits stored at the end of 80139ed0.
pub const SELECTION_DIRTY: [u32; 3] = [0x40, 0x80, 0x100];
/// Player +704 word stored before the actions replay.
pub const RESET_MODE_WORD: u32 = 2;

/// What 800c0030 grants for one level row +80 code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loadout {
    /// Codes 45400013 and 45400015: the default weapon, then the gadget.
    DefaultWeapon,
    /// Another 4540xxxx code: the gadget only.
    GadgetOnly,
    /// Codes 45400007 and 45400014: a P99 with spare rounds, then the gadget.
    /// This inventory holds no such gun; see [`Pending::host_gun`].
    SizedWeapon,
    /// Any other word takes the full loadout (800c02a0).
    Full,
}

pub fn loadout(code: u32) -> Loadout {
    if code & 0xffff_0000 != 0x4540_0000 || code & 0xffff == 0 {
        return Loadout::Full;
    }
    match code & 0xffff {
        0x13 | 0x15 => Loadout::DefaultWeapon,
        0x07 | 0x14 => Loadout::SizedWeapon,
        _ => Loadout::GadgetOnly,
    }
}

/// Item component looked up by its file, in source flush order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component {
    FirstPerson,
    ThirdPerson,
}

pub trait Target {
    /// Shared multiplayer byte; nonzero takes the multiplayer loadout.
    fn multiplayer_byte(&mut self) -> Result<u8>;
    /// 8010b650 on the player's inventory.
    fn clear_inventory(&mut self) -> Result<()>;
    /// Current level row +80.
    fn level_code(&mut self) -> Result<u32>;
    /// 8014b460 for one weapon key.
    fn grant_weapon(&mut self, key: u32) -> Result<Step<()>>;
    /// 8014bc00: key with count 1, limit 1, flags 0 and ordinal -1.
    fn grant_gadget(&mut self, key: u32) -> Result<()>;
    /// OR into the linked interface's dirty word; a NULL interface is a no-op.
    fn mark_dirty(&mut self, mask: u32) -> Result<()>;
    /// The slot and weapon value stores of 80139ed0.
    fn reselect(&mut self) -> Result<()>;
    /// 80101c90: destroy every node in all four slots of one component. A
    /// missing component is a no-op.
    fn flush_component(&mut self, component: Component) -> Result<Step<()>>;
    fn store_mode_word(&mut self, word: u32) -> Result<()>;
    /// 8010d450: action 09000765 (090007a7 when +d00 is set) with a maximum
    /// scalar, through 80132e00.
    fn reset_action(&mut self) -> Result<Step<()>>;
    /// Player virtual +134 (8010d4f0).
    fn mode_virtual(&mut self) -> Result<Step<()>>;
    /// 8015df90 then 801536c0.
    fn select_script(&mut self) -> Result<Step<()>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Multiplayer,
    ClearInventory,
    LevelCode,
    GrantWeapon,
    GrantGadget,
    GrantDirty,
    Reselect,
    SelectionDirty,
    FlushFirstPerson,
    FlushThirdPerson,
    ModeWord,
    ResetAction,
    ModeVirtual,
    SelectScript,
    Returned,
    Failed,
}

#[derive(Debug)]
pub struct Pending {
    stage: Stage,
    level_code: Option<u32>,
    host_gun: bool,
    dirty_marks: usize,
    pending: Option<&'static str>,
}

impl Default for Pending {
    fn default() -> Self {
        Self::new()
    }
}

macro_rules! step {
    ($self:ident, $expr:expr) => {
        match $expr? {
            Step::Done(value) => value,
            Step::Pending(reason) => {
                $self.pending = Some(reason);
                return Ok(Step::Pending(reason));
            }
        }
    };
}

impl Pending {
    pub fn new() -> Self {
        Self {
            stage: Stage::Multiplayer,
            level_code: None,
            host_gun: false,
            dirty_marks: 0,
            pending: None,
        }
    }
    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn level_code(&self) -> Option<u32> {
        self.level_code
    }
    /// The level starts the player with a gun, but the default weapon was
    /// granted in its place. The host has to put the gun in the player's hands.
    pub fn host_gun(&self) -> bool {
        self.host_gun
    }
    pub fn pending(&self) -> Option<&'static str> {
        self.pending
    }
    pub fn returned(&self) -> bool {
        self.stage == Stage::Returned
    }
    pub fn advance(&mut self, target: &mut impl Target) -> Result<Step<()>> {
        ensure!(self.stage != Stage::Failed, "publication reset failed");
        self.pending = None;
        let result = self.run(target);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    fn run(&mut self, t: &mut impl Target) -> Result<Step<()>> {
        loop {
            match self.stage {
                Stage::Multiplayer => {
                    if t.multiplayer_byte()? != 0 {
                        self.pending = Some("player_reset_multiplayer_loadout_800c2530");
                        return Ok(Step::Pending("player_reset_multiplayer_loadout_800c2530"));
                    }
                    self.stage = Stage::ClearInventory;
                }
                Stage::ClearInventory => {
                    t.clear_inventory()?;
                    self.stage = Stage::LevelCode;
                }
                Stage::LevelCode => {
                    let code = t.level_code()?;
                    self.level_code = Some(code);
                    self.stage = match loadout(code) {
                        Loadout::DefaultWeapon => Stage::GrantWeapon,
                        Loadout::GadgetOnly => Stage::GrantGadget,
                        Loadout::SizedWeapon => {
                            self.host_gun = true;
                            Stage::GrantWeapon
                        }
                        Loadout::Full => {
                            self.pending = Some("player_reset_full_loadout_800c02a0");
                            return Ok(Step::Pending("player_reset_full_loadout_800c02a0"));
                        }
                    };
                }
                Stage::GrantWeapon => {
                    step!(self, t.grant_weapon(DEFAULT_WEAPON));
                    self.stage = Stage::GrantGadget;
                }
                Stage::GrantGadget => {
                    t.grant_gadget(LEVEL_GADGET)?;
                    self.stage = Stage::GrantDirty;
                }
                Stage::GrantDirty => {
                    t.mark_dirty(GRANT_DIRTY)?;
                    self.dirty_marks += 1;
                    self.stage = Stage::Reselect;
                }
                Stage::Reselect => {
                    t.reselect()?;
                    self.stage = Stage::SelectionDirty;
                }
                Stage::SelectionDirty => {
                    for mask in SELECTION_DIRTY {
                        t.mark_dirty(mask)?;
                        self.dirty_marks += 1;
                    }
                    self.stage = Stage::FlushFirstPerson;
                }
                Stage::FlushFirstPerson => {
                    step!(self, t.flush_component(Component::FirstPerson));
                    self.stage = Stage::FlushThirdPerson;
                }
                Stage::FlushThirdPerson => {
                    step!(self, t.flush_component(Component::ThirdPerson));
                    self.stage = Stage::ModeWord;
                }
                Stage::ModeWord => {
                    t.store_mode_word(RESET_MODE_WORD)?;
                    self.stage = Stage::ResetAction;
                }
                Stage::ResetAction => {
                    step!(self, t.reset_action());
                    self.stage = Stage::ModeVirtual;
                }
                Stage::ModeVirtual => {
                    step!(self, t.mode_virtual());
                    self.stage = Stage::SelectScript;
                }
                Stage::SelectScript => {
                    step!(self, t.select_script());
                    self.stage = Stage::Returned;
                }
                Stage::Returned => return Ok(Step::Done(())),
                Stage::Failed => unreachable!("failed cursor is rejected on entry"),
            }
        }
    }
}

#[cfg(test)]
mod tests;
