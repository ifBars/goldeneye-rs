//! Reached effects of loader case 21.
use super::Owned;
use crate::game::player::phase21::Retained;
use anyhow::Result;
use ge_core::mission::{player::world::World, session::player_load::phase21::Stage};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ViewTail {
    pub game_view_initialized: bool,
    /// Game view rectangle, then view +0x190 width and height after the tail.
    pub game_rect: [i32; 4],
    pub game_view_size_bits: [u32; 2],
    pub render_view_rect: Option<[i32; 4]>,
    pub render_view_camera_linked: bool,
    /// View words +0x48/+0x4c.
    pub game_view_scalar_bits: [u32; 2],
    pub view_point_radius_bits: Option<u32>,
    /// The view point took the camera item's seeded position.
    pub view_point_at_camera_item: bool,
    pub position_zone: Option<u16>,
    pub position_has_previous: bool,
    pub world_view_registered: bool,
    pub registration_finished: bool,
    /// Source calls the host performs in its own renderer or loader.
    pub host_adaptations: u32,
}

/// One camera update. Positions stay private; only the height of the eye above
/// the player item and the field of view are exported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CameraUpdate {
    pub updates: u32,
    pub eye_producer_ran: bool,
    pub camera_bone: Option<u16>,
    pub fov_degrees_bits: u32,
    pub eye_height_above_item_bits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhaseTwentyOne {
    pub stage: &'static str,
    pub user_player_bound: bool,
    pub user_item_linked: bool,
    /// Snapshot refresh calls answered, and those that stored a change.
    pub snapshot_refreshes: u32,
    pub snapshot_changes: u32,
    pub controller_classic: Option<u8>,
    pub snapshot_tail_cleared: bool,
    pub input_channel_linked: bool,
    pub startpoint_linked: bool,
    pub startpoint_attached: bool,
    /// Messages the StartPoint's creation script delivered to its links.
    pub script_deliveries: u32,
    pub camera_item_created: bool,
    pub camera_registered: bool,
    pub camera_physics_bound: bool,
    pub camera_mode_zero: bool,
    pub user_camera_linked: bool,
    pub view_tail: Option<ViewTail>,
    pub camera_update: Option<CameraUpdate>,
    pub pending_dependency: &'static str,
}

fn name(stage: Stage) -> &'static str {
    match stage {
        Stage::Gate => "gate",
        Stage::Poll => "poll",
        Stage::BindingGate => "binding_gate",
        Stage::User(_) => "user",
        Stage::AfterUsers => "after_users",
        Stage::Tail => "tail",
        Stage::Complete => "complete",
        Stage::OwnerFlag => "owner_flag",
        Stage::Returned => "returned",
        Stage::Failed => "failed",
    }
}

fn view_tail(retained: &Retained) -> Option<ViewTail> {
    let view = &retained.view;
    let game = view.game.as_ref()?;
    Some(ViewTail {
        game_view_initialized: view.game_initialized,
        game_rect: game.viewport.rect,
        game_view_size_bits: [game.config.rect[2].to_bits(), game.config.rect[3].to_bits()],
        render_view_rect: view.render.map(|render| render.viewport.rect),
        render_view_camera_linked: view.render.is_some_and(|render| render.camera_linked),
        game_view_scalar_bits: game.scalars.map(f32::to_bits),
        view_point_radius_bits: view.view_point.map(|point| point.radius.to_bits()),
        view_point_at_camera_item: view.view_point.zip(retained.camera.as_ref()).is_some_and(
            |(point, camera)| {
                point.position.map(f32::to_bits) == camera.init.item_position.map(f32::to_bits)
            },
        ),
        position_zone: view.position.map(|history| history.zone),
        position_has_previous: view
            .position
            .is_some_and(|history| history.previous.is_some() && history.current[0].is_finite()),
        world_view_registered: view.world_view_registered,
        registration_finished: view.registration_finished,
        host_adaptations: view.host_adaptations,
    })
}

/// Absent until the creation operation returns.
pub(super) fn build(player: &Owned, world: &World) -> Result<Option<PhaseTwentyOne>> {
    let Some(retained) = player.phase21.as_ref() else {
        return Ok(None);
    };
    let Some(pending_dependency) = retained.pending else {
        return Ok(None);
    };
    let camera_update = match (
        retained.update,
        retained.camera.as_ref(),
        retained.user_item,
    ) {
        (Some(update), Some(camera), Some(item)) => {
            let item_height = f32::from_bits(world.item(item)?.position_bits()[1]);
            Some(CameraUpdate {
                updates: camera.updates,
                eye_producer_ran: update.produced,
                camera_bone: update.camera_bone,
                fov_degrees_bits: update.frame.view.fov_degrees.to_bits(),
                eye_height_above_item_bits: (update.frame.view.eye[1] - item_height).to_bits(),
            })
        }
        _ => None,
    };
    Ok(Some(PhaseTwentyOne {
        stage: name(retained.cursor.stage()),
        user_player_bound: retained
            .cursor
            .users()
            .first()
            .is_some_and(|user| user.player_bound),
        user_item_linked: retained.user_item.is_some(),
        snapshot_refreshes: retained.refreshes,
        snapshot_changes: retained.refresh_changes,
        controller_classic: retained.controller_classic(),
        snapshot_tail_cleared: retained.tail_cleared,
        input_channel_linked: retained.input_channel_linked,
        startpoint_linked: retained.startpoint.is_some(),
        startpoint_attached: retained.startpoint_attached,
        script_deliveries: retained.script_deliveries,
        camera_item_created: retained.camera.is_some(),
        camera_registered: retained.camera.as_ref().is_some_and(|c| c.registered),
        camera_physics_bound: retained
            .camera
            .as_ref()
            .is_some_and(|c| c.physics.is_some()),
        camera_mode_zero: retained.camera.as_ref().is_some_and(|c| c.mode.is_some()),
        user_camera_linked: retained.user_camera,
        view_tail: view_tail(retained),
        camera_update,
        pending_dependency,
    }))
}
