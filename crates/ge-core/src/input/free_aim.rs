//! Free aim for a mouse or sticks: a native extension, not original behaviour.
//!
//! The original aims with a pointer: the reticle moves over the middle of the
//! screen and the view turns once it nears an edge. A mouse and a stick have
//! no screen position, so this rule gives them one. Input moves an aim point
//! inside a small zone around the view centre, and the view turns by whatever
//! the zone cannot hold.
//!
//! The aim direction (view plus offset) always moves by exactly the input, so
//! neither the zone nor recentring ever moves a shot. A zone of zero is
//! ordinary centred aiming.
//!
//! Angles are radians, x right and y up.

/// How far the aim point may leave the view centre, and how it returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreeAim {
    /// Half-extents of the elliptical zone.
    pub zone: [f32; 2],
    /// Rate at which the view catches up with the aim point, per second.
    pub recentre: f32,
}

impl FreeAim {
    /// The view follows the input directly.
    pub const CENTRED: Self = Self {
        zone: [0.; 2],
        recentre: 0.,
    };
    /// 8 by 5 degrees. The view holds still while the hand does.
    pub const MOUSE: Self = Self {
        zone: [0.139_626_34, 0.087_266_46],
        recentre: 0.,
    };
    /// 4 by 2.5 degrees. A stick cannot cross a wide zone quickly, so the
    /// aim point leads the turn slightly and the view catches up.
    pub const STICK: Self = Self {
        zone: [0.069_813_17, 0.043_633_23],
        recentre: 8.,
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AimStep {
    /// Aim point relative to the new view centre.
    pub offset: [f32; 2],
    /// How far the view turns.
    pub view: [f32; 2],
}

/// Applies one frame of input. `pitch_room` is how far the view may still
/// turn `[down, up]`, both nonnegative. At a pitch limit the aim point can
/// still cross its zone; input beyond that is dropped.
pub fn free_aim(
    offset: [f32; 2],
    delta: [f32; 2],
    tuning: FreeAim,
    pitch_room: [f32; 2],
    seconds: f32,
) -> AimStep {
    let target = [offset[0] + delta[0], offset[1] + delta[1]];
    let zone = tuning.zone.map(|extent| extent.max(0.));
    let kept = if zone.contains(&0.) {
        [0.; 2]
    } else {
        let reach = (target[0] / zone[0]).hypot(target[1] / zone[1]);
        let scale = (-tuning.recentre * seconds).exp() / reach.max(1.);
        target.map(|value| value * scale)
    };
    let pitch = (target[1] - kept[1]).clamp(-pitch_room[0].max(0.), pitch_room[1].max(0.));
    AimStep {
        offset: [kept[0], (target[1] - pitch).clamp(-zone[1], zone[1])],
        view: [target[0] - kept[0], pitch],
    }
}
