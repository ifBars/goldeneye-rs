//! 0x801c8240: the user's camera item. The wrapperless item factory
//! (0x8027fe80) builds it, the camera handler initializes on the user's item,
//! the world registers it, then 0x8025d470 and 0x8025db50(0) run. The first
//! update runs later, at the end of the view tail.
use anyhow::{Context, Result, ensure};
use ge_core::{
    camera::{
        HandlerInit, HandlerInitGlobals, ModeChange, PhysicsFlags, TargetItem, initialize_handler,
        set_mode,
    },
    mission::player::{
        identity::{ComponentId, ItemId, PhysicsId},
        item_registry::{self, Registry},
        world::{self, World},
    },
};

/// World list mask 0x801c8240 passes at registration.
const REGISTRATION_MASK: u32 = 1;
/// Keeps camera physics identities apart from the player identities, which
/// name the player physics owners.
const PHYSICS_NAMESPACE: u64 = 1 << 63;

/// The writes 0x8025d470 makes to a new XItemPhysics. Its constructor state is
/// not reconstructed, so only these values are known.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Physics {
    /// Both arguments of 0x800ef760.
    #[expect(dead_code, reason = "Kept for the contact pass, which is not wired.")]
    pub extent: [f32; 2],
    /// Flags halfword +8: `old & flags_keep | flags_set`.
    pub flags_keep: u16,
    pub flags_set: u16,
}

pub(crate) struct Camera {
    pub item: ItemId,
    pub init: HandlerInit,
    pub registered: bool,
    pub physics: Option<Physics>,
    pub mode: Option<ModeChange>,
    /// Completed scheduled updates.
    pub updates: u32,
}

struct Components;
impl world::Components for Components {
    fn activate(&mut self, _: ItemId, _: ComponentId, _: bool) -> Result<()> {
        anyhow::bail!("camera item has no component to activate")
    }
}

/// The factory and the handler's virtual initializer on `target`, the item of
/// the user whose creation byte is set.
pub(super) fn create(world: &mut World, registry: &mut Registry, target: ItemId) -> Result<Camera> {
    let target = world.item(target)?;
    let target = TargetItem {
        position: target.position_bits().map(f32::from_bits),
        rotation: target.rotation_bits().map(f32::from_bits),
    };
    let item = world.construct_item()?;
    world.item_mut(item)?.begin_wrapperless_factory()?;
    let receipt = registry.register(
        item,
        item_registry::Budget {
            records: 65_536,
            native_bytes: 65_536 * 8,
            growth_steps: 4096,
        },
    )?;
    world.item_mut(item)?.finish_wrapperless_factory(&receipt)?;
    let init = initialize_handler(Some(&target), HandlerInitGlobals::initial());
    // The initializer stores the eye seed as the camera item's position.
    let owner = world.item_mut(item)?;
    let rotation = owner.rotation_bits();
    owner.set_pose(init.item_position.map(f32::to_bits), rotation);
    Ok(Camera {
        item,
        init,
        registered: false,
        physics: None,
        mode: None,
        updates: 0,
    })
}

impl Camera {
    /// `8027f410` skips another actor with physics flag 0x400 when the queried
    /// item is the first local user's player item. The camera initializer sets
    /// that bit unconditionally and neither reached mask operation clears it.
    pub(in crate::game::player) fn excluded_from_player_actor_contacts(&self) -> bool {
        self.physics
            .as_ref()
            .is_some_and(|physics| physics.flags_set & 0x400 != 0)
    }

    pub(super) fn register(&mut self, world: &mut World) -> Result<()> {
        ensure!(
            world.register_if_absent(self.item, REGISTRATION_MASK, &mut Components)?,
            "new camera item was already registered"
        );
        self.registered = true;
        Ok(())
    }

    /// 0x8025d470 on an item without physics.
    pub(super) fn ensure_physics(&mut self, world: &mut World) -> Result<()> {
        ensure!(
            world.item(self.item)?.physics().is_none() && self.physics.is_none(),
            "camera item already has physics"
        );
        let identity = PhysicsId::new(PHYSICS_NAMESPACE | self.item.get())?;
        world.item_mut(self.item)?.bind_physics(Some(identity));
        self.physics = Some(Physics {
            extent: [0.75; 2],
            flags_keep: 0xfcfd,
            flags_set: 0x4401,
        });
        Ok(())
    }

    /// The tail of 0x8025d590: physics flags |= 0x302.
    pub(super) fn mark_updated(&mut self) -> Result<()> {
        let physics = self.physics.as_mut().context("camera physics absent")?;
        physics.flags_set |= 0x302;
        self.updates = self
            .updates
            .checked_add(1)
            .context("camera update count overflow")?;
        Ok(())
    }

    /// 0x8025db50(handler, 0).
    pub(super) fn set_mode_zero(&mut self) -> Result<()> {
        let physics = self.physics.as_mut().context("camera physics absent")?;
        let change = set_mode(&mut self.init.handler, 0, true);
        ensure!(
            change
                == ModeChange::Applied {
                    leave_mode_22_hook: false,
                    enter_mode_10_hook: false,
                    physics: PhysicsFlags::Clear302,
                },
            "fresh camera mode change differs"
        );
        physics.flags_keep &= 0xfcfd;
        physics.flags_set &= 0xfcfd;
        self.mode = Some(change);
        Ok(())
    }
}
