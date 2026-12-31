use super::*;
use crate::mission::trigger_handlers::place;

#[test]
fn a_place_can_be_used_exactly_while_it_is_enabled() {
    let mut rt = runtime(&[]);
    let mut host = FakeHost::new();
    assert_eq!(place::inactive_poll(&rt), Status::Activate);
    rt.flags |= FLAG_ACTIVE;
    let kept = place::active_update(&mut rt, &mut host);
    assert_eq!(kept, Status::Unchanged);
    rt.header = HEADER_DISABLED;
    let left = place::active_update(&mut rt, &mut host);
    assert_eq!(left, Status::Deactivate);
    rt.flags = 0;
    assert_eq!(place::inactive_poll(&rt), Status::Unchanged);
}
