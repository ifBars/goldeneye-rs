//! Loader phase 21 after player publication (0x8000ef78): the completion
//! poll, the per-user player/camera binding 0x8000fb30 and the view tail that
//! ends by queueing phase 22.
//!
//! Source order per user: resolve the completion object, store the user's
//! player (or NULL), refresh the user record (0x801c79e0: user+34 = player+4,
//! the player's own EXItem), link the player tuning word, look up and attach
//! the StartPoint at the item's position (0x80020510), then create the
//! user's camera item (0x801c8240). The tail configures the first user's
//! render view, registers the world view (0x8032b450), runs each user's
//! camera handler update once (vtable +0x14 = 0x8025d590), then writes the
//! wait/pending loader words (28, 22).
//!
//! Effects go through [`Target`]; this module owns order, branching and the
//! resumable cursor. Network-session paths and source NULL dereferences are
//! rejected, never substituted.
use anyhow::{Result, bail, ensure};

use super::publication::{Phase21Poll, UserCompletion, binds_player, poll_phase21};
pub use crate::mission::player::constructor::initializer_tail::Step;

pub mod snapshot;
pub mod startpoint;

/// Resource/state word that skips phase-21 binding (frontend world).
pub const SKIP_RESOURCE_WORD: u32 = 0x0108_0004;
/// 0x80020510 horizontal match limit (0.015).
pub const STARTPOINT_HORIZONTAL_LIMIT: f32 = f32::from_bits(0x3c75_c28f);
/// 0x80020510 vertical match limit (0.4).
pub const STARTPOINT_VERTICAL_LIMIT: f32 = f32::from_bits(0x3ecc_cccd);

/// 0x80020510: first StartPoint (catalog order) whose runtime position (+0x10
/// lanes) is within 0.015 horizontally and below 0.4 vertically of
/// `position`. The rotation argument is not read by the source.
pub fn find_startpoint_near(catalog: &[[f32; 4]], position: [f32; 4]) -> Option<usize> {
    catalog.iter().position(|candidate| {
        let dx = candidate[0] - position[0];
        let dz = candidate[2] - position[2];
        // ps_mul/ps_sum0 on (dx, 0) then a fused dz term.
        let squared = dz.mul_add(dz, dx * dx + 0.0 * 0.0);
        // The reciprocal square root estimate with one refinement is replaced
        // by an exact root; exact zero stays zero as in the source.
        let horizontal = if squared == 0.0 { 0.0 } else { squared.sqrt() };
        let vertical = (candidate[1] - position[1]).abs();
        matches!(
            horizontal.partial_cmp(&STARTPOINT_HORIZONTAL_LIMIT),
            Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
        ) && vertical < STARTPOINT_VERTICAL_LIMIT
    })
}

/// Render-view rectangle words (+0x34, +0x38, +0x3c, +0x40) converted through
/// the signed-integer double bias, in that stack order.
pub fn view_rect(words: [i32; 4]) -> [f32; 4] {
    words.map(|word| word as f64 as f32)
}

/// The five snapshot refresh helpers called by 0x801c79e0. Each recomputes
/// part of the user record and returns whether it changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapshotRefresh {
    At801c82f0,
    At801cd900,
    At801cdaa0,
    At801cdc30,
    At801cde70,
}

const FIRST_REFRESH: [SnapshotRefresh; 5] = [
    SnapshotRefresh::At801c82f0,
    SnapshotRefresh::At801cd900,
    SnapshotRefresh::At801cdaa0,
    SnapshotRefresh::At801cdc30,
    SnapshotRefresh::At801cde70,
];

pub trait Target {
    /// Phase gate word (owner 0x805c94a8 +0x150).
    fn phase_resource_word(&mut self) -> Result<u32>;
    /// Per-user completion views, as consumed by the phase-21 poll.
    fn user_completions(&mut self) -> Result<Vec<UserCompletion>>;
    /// Binding gate word 0x805d1804.
    fn binding_resource_word(&mut self) -> Result<u32>;
    /// Current local user count (re-read every loop iteration).
    fn user_count(&mut self) -> Result<usize>;
    /// Completion object after the optional manager remap (0x801d4710).
    fn resolve_completion(&mut self, user: usize) -> Result<UserCompletion>;
    /// user+38 = owning player (`true`) or NULL.
    fn store_user_player(&mut self, user: usize, bound: bool) -> Result<()>;
    /// user+34 = player+4; then, when present, user+7c/80/84 = 0. Returns
    /// whether the item is non-NULL.
    fn link_user_item(&mut self, user: usize) -> Result<bool>;
    fn refresh_snapshot(&mut self, user: usize, call: SnapshotRefresh) -> Result<Step<bool>>;
    /// Session mode word (manager 0x805d5460 +0x30).
    fn session_mode(&mut self) -> Result<u32>;
    /// manager+14 non-NULL and manager+10 NULL.
    fn network_join_active(&mut self) -> Result<bool>;
    /// user+8c..+108 = 0.
    fn clear_snapshot_tail(&mut self, user: usize) -> Result<()>;
    /// player+574 = user+88.
    fn link_player_tuning(&mut self, user: usize) -> Result<()>;
    /// user+34 item position +0xf8 (four lanes).
    fn user_item_position(&mut self, user: usize) -> Result<[f32; 4]>;
    /// StartPoint catalog 0x805cda3c runtime positions, catalog order.
    fn startpoint_positions(&mut self) -> Result<Vec<[f32; 4]>>;
    /// item+15c = StartPoint; StartPoint+c = item.
    fn attach_startpoint(&mut self, user: usize, startpoint: usize) -> Result<()>;
    /// StartPoint virtual +0x2c (0x8003f1a0).
    fn startpoint_attached(&mut self, user: usize, startpoint: usize) -> Result<Step<()>>;
    /// user+10c.
    fn set_camera_creation_flag(&mut self, user: usize, value: bool) -> Result<()>;
    /// 0x8027fe80(NULL, -1, XItemHandler_Camera, 1, NULL), including the
    /// handler factory and init virtual. `false` is a NULL item.
    fn create_camera_item(&mut self, user: usize) -> Result<Step<bool>>;
    /// user+3c = camera item or NULL.
    fn store_user_camera(&mut self, user: usize, present: bool) -> Result<()>;
    /// World manager vtable +0xbc slot +0x28 registration.
    fn register_camera(&mut self, user: usize) -> Result<Step<()>>;
    /// 0x8025d470.
    fn ensure_camera_physics(&mut self, user: usize) -> Result<Step<()>>;
    /// 0x8025db50(handler, 0).
    fn set_camera_mode_zero(&mut self, user: usize) -> Result<Step<()>>;

    /// Small-data byte 0x806eb9d8 +1.
    fn restore_byte_set(&mut self) -> Result<bool>;
    fn call_800caf40(&mut self) -> Result<Step<()>>;
    /// Game owner byte +0x646.
    fn game_byte_646(&mut self) -> Result<u8>;
    fn call_80009a40(&mut self) -> Result<Step<()>>;
    /// 0x801ad470(manager) is non-NULL.
    fn lookup_801ad470(&mut self) -> Result<bool>;
    fn call_80170c90(&mut self) -> Result<Step<()>>;
    /// First user's render camera (+0x120[0] when +0x11c > 0) rectangle words
    /// +0x34..+0x40; `None` when the user has no render camera.
    fn render_view_rect_words(&mut self) -> Result<Option<[i32; 4]>>;
    /// 0x8000ab50 and the listener writes from the render view eye.
    fn configure_listener(&mut self) -> Result<Step<()>>;
    /// Game +204/+206 = 0x280, +208 = 0, +1fc/+200 = render camera +64/+68.
    fn store_game_view_defaults(&mut self) -> Result<()>;
    /// 0x802cbbf0(game+19c, rect).
    fn configure_game_view(&mut self, rect: [f32; 4]) -> Result<Step<()>>;
    /// Game +1e4/+1e8 = loader scalars +c0/+c4.
    fn copy_loader_scalars(&mut self) -> Result<()>;
    /// Render view vtable(+5c) slot +0xc with 0.
    fn render_view_virtual(&mut self) -> Result<Step<()>>;
    /// 0x8032b450(world, first map, game+19c, game+284 matrix).
    fn register_world_view(&mut self) -> Result<Step<()>>;
    /// 0x802deb10(1), then owner byte +0x102 = 1.
    fn finish_view_registration(&mut self) -> Result<Step<()>>;
    /// user+3c item and its +154 handler are both non-NULL.
    fn camera_handler_present(&mut self, user: usize) -> Result<bool>;
    /// Handler vtable +0x14: the scheduled camera update 0x8025d590.
    fn update_camera(&mut self, user: usize) -> Result<Step<()>>;
    /// Clear byte 0x806eb9d8 +1.
    fn clear_restore_byte(&mut self) -> Result<()>;
    /// manager+14 is non-NULL.
    fn manager_14_present(&mut self) -> Result<bool>;
    /// 0x801d69e0(manager+14, 0x200).
    fn set_owner_flag_200(&mut self) -> Result<Step<()>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refresh {
    First(usize),
    FirstRepeat,
    Second,
    SecondRepeat,
    Tail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UserStage {
    Resolve,
    LinkItem,
    Refresh(Refresh),
    Tuning,
    StartPoint,
    StartPointVirtual(usize),
    CreationFlag,
    CreateCamera,
    RegisterCamera,
    CameraPhysics,
    CameraMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TailStage {
    RestoreByte,
    Game646,
    Lookup,
    View,
    Listener,
    GameViewDefaults,
    GameView,
    Scalars,
    ViewVirtual,
    WorldView,
    FinishView,
    CameraUpdate(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Gate,
    Poll,
    BindingGate,
    User(usize),
    AfterUsers,
    Tail,
    Complete,
    OwnerFlag,
    Returned,
    Failed,
}

/// Per-user binding results retained as evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UserBinding {
    pub player_bound: bool,
    pub startpoint: Option<usize>,
    pub camera_item: Option<bool>,
    pub camera_updated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advance {
    /// Not every user has a linked completion; phase stays 21.
    Waiting { complete: usize, users: usize },
    /// A provider is pending; nothing after `stage` ran.
    Pending(&'static str),
    /// Completion stores ran: the loader must queue phase 22.
    QueuePhase22,
}

#[derive(Debug)]
pub struct Phase21 {
    stage: Stage,
    user_stage: UserStage,
    tail_stage: TailStage,
    skipped: bool,
    rect: Option<[f32; 4]>,
    users: Vec<UserBinding>,
}

macro_rules! step {
    ($expr:expr) => {
        match $expr? {
            Step::Done(value) => value,
            Step::Pending(reason) => return Ok(Some(Advance::Pending(reason))),
        }
    };
}

impl Default for Phase21 {
    fn default() -> Self {
        Self::new()
    }
}

impl Phase21 {
    pub fn new() -> Self {
        Self {
            stage: Stage::Gate,
            user_stage: UserStage::Resolve,
            tail_stage: TailStage::RestoreByte,
            skipped: false,
            rect: None,
            users: Vec::new(),
        }
    }
    pub fn stage(&self) -> Stage {
        self.stage
    }
    /// The phase gate word skipped the poll, binding and view tail.
    pub fn skipped(&self) -> bool {
        self.skipped
    }
    pub fn users(&self) -> &[UserBinding] {
        &self.users
    }
    /// Render-view rectangle passed to 0x802cbbf0.
    pub fn view_rect(&self) -> Option<[f32; 4]> {
        self.rect
    }

    pub fn advance(&mut self, target: &mut impl Target) -> Result<Advance> {
        ensure!(self.stage != Stage::Failed, "phase21 binding failed");
        ensure!(self.stage != Stage::Returned, "phase21 already completed");
        match self.run(target) {
            Ok(Some(advance)) => Ok(advance),
            Ok(None) => bail!("phase21 cursor stopped without a result"),
            Err(error) => {
                self.stage = Stage::Failed;
                Err(error)
            }
        }
    }

    fn user(&mut self, index: usize) -> &mut UserBinding {
        if self.users.len() <= index {
            self.users.resize(index + 1, UserBinding::default());
        }
        &mut self.users[index]
    }

    fn mode_gate(&mut self, t: &mut impl Target) -> Result<()> {
        let mode = t.session_mode()?;
        if matches!(mode, 1 | 2) && t.network_join_active()? {
            bail!("network snapshot packet branch of 0x801c79e0 is not reconstructed");
        }
        Ok(())
    }

    fn run(&mut self, t: &mut impl Target) -> Result<Option<Advance>> {
        loop {
            match self.stage {
                Stage::Gate => {
                    if t.phase_resource_word()? == SKIP_RESOURCE_WORD {
                        self.skipped = true;
                        self.stage = Stage::Complete;
                    } else {
                        self.stage = Stage::Poll;
                    }
                }
                Stage::Poll => match poll_phase21(&t.user_completions()?) {
                    Phase21Poll::Waiting { complete, users } => {
                        return Ok(Some(Advance::Waiting { complete, users }));
                    }
                    Phase21Poll::Ready { .. } => self.stage = Stage::BindingGate,
                },
                Stage::BindingGate => {
                    let word = t.binding_resource_word()?;
                    self.stage = if word.wrapping_sub(0x0108_0000) == 4 {
                        Stage::Tail
                    } else {
                        Stage::User(0)
                    };
                    self.user_stage = UserStage::Resolve;
                }
                Stage::User(index) => {
                    if self.user_stage == UserStage::Resolve && index >= t.user_count()? {
                        self.stage = Stage::AfterUsers;
                        continue;
                    }
                    if let Some(advance) = self.run_user(t, index)? {
                        return Ok(Some(advance));
                    }
                    self.user_stage = UserStage::Resolve;
                    self.stage = Stage::User(index + 1);
                }
                Stage::AfterUsers => {
                    if t.network_join_active()? {
                        bail!("phase21 network join replay (0x801b9540) is not reconstructed");
                    }
                    self.stage = Stage::Tail;
                }
                Stage::Tail => {
                    if let Some(advance) = self.run_tail(t)? {
                        return Ok(Some(advance));
                    }
                    self.stage = Stage::Complete;
                }
                Stage::Complete => {
                    t.clear_restore_byte()?;
                    self.stage = Stage::OwnerFlag;
                }
                Stage::OwnerFlag => {
                    if t.phase_resource_word()? != SKIP_RESOURCE_WORD && t.manager_14_present()? {
                        step!(t.set_owner_flag_200());
                    }
                    self.stage = Stage::Returned;
                    return Ok(Some(Advance::QueuePhase22));
                }
                Stage::Returned | Stage::Failed => {
                    bail!("phase21 cursor is not resumable from {:?}", self.stage)
                }
            }
        }
    }

    /// One 0x8000fb30 iteration. `Ok(None)` means the user finished.
    fn run_user(&mut self, t: &mut impl Target, index: usize) -> Result<Option<Advance>> {
        loop {
            match self.user_stage {
                UserStage::Resolve => {
                    let completion = t.resolve_completion(index)?;
                    let bound = completion.user_present && binds_player(completion.object);
                    t.store_user_player(index, bound)?;
                    self.user(index).player_bound = bound;
                    self.user_stage = UserStage::LinkItem;
                }
                UserStage::LinkItem => {
                    ensure!(
                        self.user(index).player_bound,
                        "user refresh would read the item of a NULL player"
                    );
                    ensure!(
                        t.link_user_item(index)?,
                        "phase21 binding would read a NULL user item"
                    );
                    self.user_stage = UserStage::Refresh(Refresh::First(0));
                }
                UserStage::Refresh(refresh) => match refresh {
                    Refresh::First(call) => {
                        if step!(t.refresh_snapshot(index, FIRST_REFRESH[call])) {
                            self.user_stage = UserStage::Refresh(Refresh::FirstRepeat);
                        } else if call + 1 < FIRST_REFRESH.len() {
                            self.user_stage = UserStage::Refresh(Refresh::First(call + 1));
                        } else {
                            self.user_stage = UserStage::Refresh(Refresh::Second);
                        }
                    }
                    Refresh::FirstRepeat => {
                        step!(t.refresh_snapshot(index, SnapshotRefresh::At801c82f0));
                        self.mode_gate(t)?;
                        self.user_stage = UserStage::Refresh(Refresh::Second);
                    }
                    Refresh::Second => {
                        self.user_stage =
                            if step!(t.refresh_snapshot(index, SnapshotRefresh::At801cd900)) {
                                UserStage::Refresh(Refresh::SecondRepeat)
                            } else {
                                UserStage::Refresh(Refresh::Tail)
                            };
                    }
                    Refresh::SecondRepeat => {
                        step!(t.refresh_snapshot(index, SnapshotRefresh::At801c82f0));
                        self.mode_gate(t)?;
                        self.user_stage = UserStage::Refresh(Refresh::Tail);
                    }
                    Refresh::Tail => {
                        t.clear_snapshot_tail(index)?;
                        self.user_stage = UserStage::Tuning;
                    }
                },
                UserStage::Tuning => {
                    t.link_player_tuning(index)?;
                    self.user_stage = UserStage::StartPoint;
                }
                UserStage::StartPoint => {
                    let position = t.user_item_position(index)?;
                    let found = find_startpoint_near(&t.startpoint_positions()?, position);
                    self.user(index).startpoint = found;
                    self.user_stage = match found {
                        Some(startpoint) => {
                            t.attach_startpoint(index, startpoint)?;
                            UserStage::StartPointVirtual(startpoint)
                        }
                        None => UserStage::CreationFlag,
                    };
                }
                UserStage::StartPointVirtual(startpoint) => {
                    step!(t.startpoint_attached(index, startpoint));
                    self.user_stage = UserStage::CreationFlag;
                }
                UserStage::CreationFlag => {
                    // 0x801c8240 runs only for a non-NULL user+34 (checked above).
                    t.set_camera_creation_flag(index, true)?;
                    self.user_stage = UserStage::CreateCamera;
                }
                UserStage::CreateCamera => {
                    let present = step!(t.create_camera_item(index));
                    t.store_user_camera(index, present)?;
                    t.set_camera_creation_flag(index, false)?;
                    self.user(index).camera_item = Some(present);
                    if !present {
                        return Ok(None);
                    }
                    self.user_stage = UserStage::RegisterCamera;
                }
                UserStage::RegisterCamera => {
                    step!(t.register_camera(index));
                    self.user_stage = UserStage::CameraPhysics;
                }
                UserStage::CameraPhysics => {
                    step!(t.ensure_camera_physics(index));
                    self.user_stage = UserStage::CameraMode;
                }
                UserStage::CameraMode => {
                    step!(t.set_camera_mode_zero(index));
                    return Ok(None);
                }
            }
        }
    }

    /// 0x8000f0f0..f48c. `Ok(None)` means the tail finished.
    fn run_tail(&mut self, t: &mut impl Target) -> Result<Option<Advance>> {
        loop {
            match self.tail_stage {
                TailStage::RestoreByte => {
                    if t.restore_byte_set()? {
                        step!(t.call_800caf40());
                    }
                    self.tail_stage = TailStage::Game646;
                }
                TailStage::Game646 => {
                    if t.game_byte_646()? == 0 {
                        step!(t.call_80009a40());
                    }
                    self.tail_stage = TailStage::Lookup;
                }
                TailStage::Lookup => {
                    if t.lookup_801ad470()? {
                        step!(t.call_80170c90());
                    }
                    self.tail_stage = TailStage::View;
                }
                TailStage::View => {
                    let Some(words) = t.render_view_rect_words()? else {
                        bail!("phase21 view setup would dereference a NULL render camera");
                    };
                    self.rect = Some(view_rect(words));
                    self.tail_stage = TailStage::Listener;
                }
                TailStage::Listener => {
                    step!(t.configure_listener());
                    self.tail_stage = TailStage::GameViewDefaults;
                }
                TailStage::GameViewDefaults => {
                    t.store_game_view_defaults()?;
                    self.tail_stage = TailStage::GameView;
                }
                TailStage::GameView => {
                    let rect = self.rect.expect("rect read before game view");
                    step!(t.configure_game_view(rect));
                    self.tail_stage = TailStage::Scalars;
                }
                TailStage::Scalars => {
                    t.copy_loader_scalars()?;
                    self.tail_stage = TailStage::ViewVirtual;
                }
                TailStage::ViewVirtual => {
                    step!(t.render_view_virtual());
                    self.tail_stage = TailStage::WorldView;
                }
                TailStage::WorldView => {
                    step!(t.register_world_view());
                    self.tail_stage = TailStage::FinishView;
                }
                TailStage::FinishView => {
                    step!(t.finish_view_registration());
                    self.tail_stage = TailStage::CameraUpdate(0);
                }
                TailStage::CameraUpdate(index) => {
                    if index >= t.user_count()? {
                        return Ok(None);
                    }
                    if t.camera_handler_present(index)? {
                        step!(t.update_camera(index));
                        self.user(index).camera_updated = true;
                    }
                    self.tail_stage = TailStage::CameraUpdate(index + 1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
