//! The second local player of a split screen. A native stand-in: the original
//! constructs every local player in full, and only the first user's
//! constructor is reconstructed.
//!
//! A guest starts as a copy of the first player's movement state and then
//! lives on its own: its own position, look, physics body and camera. It is
//! not registered in the world's item lists, so triggers and other actors do
//! not see it, and it holds the first player's idle pose.
use super::{
    MovementFacts, MovementOwners, Owned,
    phase21::update::{ViewBones, aim_angles, produce, view_bones},
};
use anyhow::{Context, Result, ensure};
use ge_core::{
    animation::skeleton::Skeleton,
    camera::{
        CameraHandler, CameraView, EyeProduction, PlayerCameraSource, PostBlendHook, ViewOverride,
        build_view_up, evaluate_source,
    },
    mission::player::{constructor::PendingReset, item::Item, physics, world::World},
};

pub(in crate::game) struct Guest {
    item: Item,
    reset: PendingReset,
    physics: physics::Owner,
    facts: MovementFacts,
    skeleton: Skeleton,
    camera_bone: usize,
    aim_bone: Option<usize>,
    handler: CameraHandler,
    fov_degrees: f32,
}

impl Owned {
    /// A copy of this player, once its movement and camera run.
    pub fn guest(&mut self, world: &mut World) -> Result<Option<Guest>> {
        let Some(owners) = self.movement_owners(world)? else {
            return Ok(None);
        };
        let facts = owners.facts;
        let item = owners.item.clone();
        let reset = owners.reset.clone();
        let physics = owners.physics.clone();
        let Some(camera) = self.phase21.as_ref().and_then(|p| p.camera.as_ref()) else {
            return Ok(None);
        };
        let handler = camera.init.handler;
        let fov_degrees = f32::from_bits(
            self.base
                .word(0x720)
                .context("player field of view is unknown")?,
        );
        let id = self.base.item().context("guest source item is absent")?;
        let Ok(bones) = view_bones(self, world, id)? else {
            return Ok(None);
        };
        Ok(Some(Guest {
            item,
            reset,
            physics,
            facts,
            skeleton: bones.skeleton.clone(),
            camera_bone: bones.camera,
            aim_bone: bones.aim,
            handler,
            fov_degrees,
        }))
    }
}

impl Guest {
    pub fn movement_owners(&mut self) -> Result<MovementOwners<'_>> {
        self.facts.refresh(&self.reset)?;
        Ok(MovementOwners {
            item: &mut self.item,
            reset: &mut self.reset,
            physics: &self.physics,
            facts: self.facts,
        })
    }

    pub fn item(&self) -> &Item {
        &self.item
    }

    /// The view the ordinary eye and camera rules give for this player.
    pub fn view(&self) -> Result<CameraView> {
        let bones = ViewBones {
            skeleton: &self.skeleton,
            camera: self.camera_bone,
            aim: self.aim_bone,
        };
        let bone = bones.camera_bone(aim_angles(&self.reset)?)?;
        let EyeProduction::Written(writes) = produce(&self.item, &self.reset, bone)? else {
            anyhow::bail!("second player eye producer returned without a view");
        };
        let handler = &self.handler;
        ensure!(
            !handler.transition.active && handler.shake_amplitude == 0.0,
            "second player camera needs a transition or shake producer"
        );
        let source = evaluate_source(
            handler,
            &PlayerCameraSource {
                view: writes.view,
                fov_degrees: self.fov_degrees,
                view_override: ViewOverride::Inactive,
                player_new: None,
                render_camera_present: true,
                post_blend_hook: PostBlendHook::NotRequested,
            },
        )?;
        Ok(CameraView {
            eye: source.eye,
            target: source.target,
            up: build_view_up(
                source.eye,
                source.target,
                source.roll,
                handler.extra_roll,
                handler.fixed_up,
            ),
            fov_degrees: self.fov_degrees,
        })
    }
}
