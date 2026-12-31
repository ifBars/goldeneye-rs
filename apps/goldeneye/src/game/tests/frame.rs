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
            players: Default::default(),
            movement_probe: None,
            hud_event: None,
            visit: None,
            aim_targets: false,
            guns: Default::default(),
            duel_probe: None,
            duel_collect: false,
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
    assert!(receipt.views.iter().all(|view| view.camera.is_none()));
    assert!(receipt.movement.is_none());
}
