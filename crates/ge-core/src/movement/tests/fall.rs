use super::body;
use crate::movement::body::CONTACT_GROUND;
use crate::movement::fall::{FallOutcome, FallState, LandingGates, update};

fn state() -> FallState {
    FallState {
        dt: 0.5,
        local_velocity: [1.; 4],
        angular_velocity: [0., 2., 0., 0.],
        world_displacement: [0.; 4],
        angular_displacement: [0.; 4],
        air_velocity: [2., 0., -4., 0.],
        recovering: false,
        recovery_timer: 0.,
        fall_distance: 0.,
        field_564: 1.,
        damage_scale: 10.,
    }
}

const ON: LandingGates = LandingGates {
    impact_enabled: true,
    damage_enabled: true,
};

#[test]
fn airborne_moves_with_air_velocity_and_accumulates_fall() {
    let mut s = state();
    let mut b = body();
    b.vertical_speed = -12.;
    let out = update(&mut s, &b, ON);
    assert_eq!(
        out,
        FallOutcome::Airborne {
            lethal_request: false
        }
    );
    assert_eq!(s.world_displacement, [1., 0., -2., 0.]);
    assert_eq!(s.angular_displacement, [0., 1., 0., 0.]);
    assert_eq!(s.local_velocity, [0.; 4]);
    assert_eq!(s.angular_velocity, [0.; 4]);
    assert_eq!(s.fall_distance, 6.);

    s.fall_distance = 39.;
    let out = update(&mut s, &b, ON);
    assert_eq!(
        out,
        FallOutcome::Airborne {
            lethal_request: true
        }
    );
}

#[test]
fn landing_damage_needs_both_gates_and_threshold() {
    let mut b = body();
    b.contact = CONTACT_GROUND;
    let mut s = state();
    s.fall_distance = 7.;
    let out = update(&mut s, &b, ON);
    assert_eq!(
        out,
        FallOutcome::Landed {
            heavy_impact: true,
            damage: Some(0.1f32 * 5. * 10.)
        }
    );
    let out = update(&mut state(), &b, ON);
    assert_eq!(
        out,
        FallOutcome::Landed {
            heavy_impact: false,
            damage: None
        }
    );
    let mut s = state();
    s.fall_distance = 7.;
    let gates = LandingGates {
        impact_enabled: true,
        damage_enabled: false,
    };
    assert_eq!(
        update(&mut s, &b, gates),
        FallOutcome::Landed {
            heavy_impact: true,
            damage: None
        }
    );
    let mut s = state();
    s.fall_distance = 7.;
    let gates = LandingGates {
        impact_enabled: false,
        damage_enabled: true,
    };
    assert_eq!(
        update(&mut s, &b, gates),
        FallOutcome::Landed {
            heavy_impact: false,
            damage: None
        }
    );
}

#[test]
fn recovery_timer_counts_down() {
    let b = body();
    let mut s = state();
    s.recovering = true;
    s.recovery_timer = 0.75;
    assert_eq!(
        update(&mut s, &b, ON),
        FallOutcome::Recovering {
            expired: false,
            lethal_request: false
        }
    );
    assert_eq!(s.recovery_timer, 0.25);
    assert_eq!(
        update(&mut s, &b, ON),
        FallOutcome::Recovering {
            expired: true,
            lethal_request: false
        }
    );
    let mut s = state();
    s.recovering = true;
    s.recovery_timer = 5.;
    s.field_564 = 0.;
    assert_eq!(
        update(&mut s, &b, ON),
        FallOutcome::Recovering {
            expired: true,
            lethal_request: false
        }
    );
}
