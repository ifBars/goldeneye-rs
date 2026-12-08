//! PlayerNew constructor suffix after the initializer returns: the selected
//! StartPoint pose, the world-zone query at that new position and the incoming
//! user string. The string is the local user's +1c name, assigned by the
//! local-user factory from a default literal or a profile-record override.
//! An unresolved profile name stays pending rather than choosing either path.
use super::{Owned, world_hooks};
use anyhow::{Context, Result, ensure};
use ge_core::mission::player::{
    base_handler,
    constructor::{
        final_tail::{
            PairRegion, Pending, Target,
            name::{Application, NameTarget},
        },
        initializer_tail::Step,
    },
    world::World,
};
use ge_core::mission::session::Session;

/// 80108230 needs the local user's +1c string, which depends on profile data.
pub(super) const USER_STRING_DEPENDENCY: &str = "player_local_user_name_string";

struct Owners<'a> {
    player: &'a mut Owned,
    world: &'a mut World,
    mission: &'a crate::mission::MissionContext,
    session: &'a Session,
    hook: &'a world_hooks::Attempt,
}
impl Owners<'_> {
    fn item(&mut self) -> Result<&mut ge_core::mission::player::item::Item> {
        let id = self.player.base.item().context("final tail item absent")?;
        self.world.item_mut(id)
    }
}
impl Target for Owners<'_> {
    fn store_item_pair(&mut self, region: PairRegion, lanes: [u32; 2]) -> Result<()> {
        let (rotation, second) = match region {
            PairRegion::PositionLow => (false, false),
            PairRegion::PositionHigh => (false, true),
            PairRegion::RotationLow => (true, false),
            PairRegion::RotationHigh => (true, true),
        };
        self.item()?.store_start_point_pair(rotation, second, lanes);
        Ok(())
    }
    fn clear_item_dirty(&mut self) -> Result<()> {
        self.item()?.clear_start_point_dirty()
    }
    fn query_world_zone(&mut self, position_bits: [u32; 4]) -> Result<Step<u32>> {
        self.hook.ensure_current()?;
        // Same 8032ac70 lookup as the constructor-origin query, now at the
        // StartPoint position that was just stored.
        let zone = crate::game::world::zones::player_origin(self.mission, position_bits)?;
        ensure!(
            u32::from(zone.callback_zone) == zone.packed >> 16,
            "world zone word and stored halfword differ"
        );
        Ok(Step::Done(zone.packed))
    }
    fn store_item_zone(&mut self, zone: u16) -> Result<()> {
        self.item()?.set_zone(zone);
        Ok(())
    }
    fn apply_user_string(&mut self) -> Result<Step<()>> {
        self.hook.ensure_current()?;
        // Validate the retained player request again on each resume, before
        // touching the same player's display-name or notification owner.
        let Some(name) = self
            .session
            .local_user_name_for_player(&self.player.request)?
        else {
            return Ok(Step::Pending(USER_STRING_DEPENDENCY));
        };
        if self.player.final_name.is_none() {
            self.player.final_name = Some(Application::new(name, false)?);
        }
        let application = self
            .player
            .final_name
            .as_mut()
            .expect("retained name application");
        application.advance(&mut NameOwners(&mut self.player.base))
    }
}

struct NameOwners<'a>(&'a mut base_handler::Owner);

impl NameTarget for NameOwners<'_> {
    fn current_name(&mut self) -> Result<Step<&[u16]>> {
        Ok(self
            .0
            .player_name()
            .map_or(Step::Pending("player_name_owner"), Step::Done))
    }

    fn write_name(&mut self, name: &[u16]) -> Result<Step<()>> {
        self.0.write_player_name(name)?;
        Ok(Step::Done(()))
    }

    fn has_receiver(&mut self) -> Result<Step<bool>> {
        // A constructor-owned NULL is known absence. A bound receiver needs
        // its actual callback, not a fabricated completion.
        Ok(self
            .0
            .word(0x4f8)
            .map_or(Step::Pending("player_name_receiver"), |word| {
                Step::Done(word != 0)
            }))
    }

    fn notify(&mut self, event: u8) -> Result<Step<()>> {
        ensure!(event == 2, "unexpected player-name notification");
        Ok(Step::Pending("player_name_notification"))
    }
}

pub(super) fn initialize(
    player: &mut Owned,
    world: &mut World,
    mission: &crate::mission::MissionContext,
    session: &Session,
    hook: &world_hooks::Attempt,
) -> Result<()> {
    hook.ensure_current()?;
    let returned = player
        .initializer_tail
        .as_ref()
        .and_then(|tail| tail.initializer_return());
    if returned.is_none() {
        return Ok(());
    }
    if player.final_tail.is_none() {
        // The source ignores the initializer's return value here.
        player.final_tail = Some(Pending::begin(returned, player.request.pose())?);
    }
    let mut tail = player.final_tail.take().expect("retained final tail");
    let result = tail.advance(&mut Owners {
        player,
        world,
        mission,
        session,
        hook,
    });
    player.final_tail = Some(tail);
    result?;
    hook.ensure_current()
}
