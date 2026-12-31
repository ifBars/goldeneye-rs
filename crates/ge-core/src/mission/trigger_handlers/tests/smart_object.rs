use super::*;
use crate::mission::trigger_handlers::smart_object;

#[test]
fn a_smart_object_can_be_used_exactly_while_it_is_enabled() {
    let mut rt = runtime(&[]);
    let mut host = FakeHost::new();
    assert_eq!(smart_object::inactive_poll(&rt), Status::Activate);
    rt.flags |= FLAG_ACTIVE;
    let kept = smart_object::active_update(&mut rt, &mut host);
    assert_eq!(kept, Status::Unchanged);
    rt.header = HEADER_DISABLED;
    let left = smart_object::active_update(&mut rt, &mut host);
    assert_eq!(left, Status::Deactivate);
    rt.flags = 0;
    assert_eq!(smart_object::inactive_poll(&rt), Status::Unchanged);
}
