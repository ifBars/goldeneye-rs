use std::time::{Duration, Instant};

use ge_core::frame::{driver::Iteration, schedule::Slot};

#[test]
fn worker_seam_runs_source_order_without_promoting_missing_slots() {
    let epoch = Instant::now();
    let mut driver = crate::game::frame::WorkerLoop::<()>::new(epoch).unwrap();
    let receipt = driver.iterate(
        &mut (),
        crate::game::frame::Request {
            requested_at: epoch + Duration::from_millis(20),
            input: crate::gameplay_input::player::PlayerInput::keyboard_mouse(
                ge_core::input::RemoteStatus::from_hold(0, 0, ge_core::input::DeviceType::Nunchuk),
            ),
            movement_probe: None,
            hud_event: None,
            aim: Default::default(),
            weapon: None,
        },
    );
    let Iteration::Ran { trace, .. } = receipt.iteration else {
        panic!("authored due request did not dispatch a frame")
    };
    assert!(!trace.complete());
    assert!(!trace.stopped);
    assert_eq!(trace.visits[0].slot, Slot::OuterServiceA);
    let pending = trace.pending().collect::<Vec<_>>();
    assert!(pending.contains(&Slot::OuterServiceA));
    assert!(pending.contains(&Slot::RenderSubmit));
    assert!(pending.contains(&Slot::Present));
    assert!(!pending.contains(&Slot::PhysicsScaled));
    assert!(receipt.camera.is_none());
    assert!(receipt.movement.is_none());
}
