use super::*;
use std::{cell::Cell, collections::BTreeMap, rc::Rc};

#[derive(Default)]
struct Request {
    stop: Rc<Cell<u8>>,
    hit: bool,
}
#[derive(Clone, Copy, Default)]
struct Action {
    hit: Option<bool>,
    stop: Option<u8>,
    next: Option<Option<u32>>,
    fail: bool,
}
#[derive(Clone, Copy)]
enum Kind {
    Script,
    Children,
}
#[derive(Default)]
struct Fixture {
    first: Option<u32>,
    manager: BTreeMap<u32, (u32, Option<u32>)>,
    items: BTreeMap<u32, Option<u32>>,
    next: BTreeMap<u32, Option<u32>>,
    flags: BTreeMap<u32, u8>,
    bounds: BTreeMap<u32, Bounds>,
    poses: BTreeMap<u32, [f32; 16]>,
    contexts: BTreeMap<u32, u32>,
    ordinary: BTreeMap<u32, Option<u32>>,
    active: BTreeMap<u32, u8>,
    nested: BTreeMap<u32, Option<u32>>,
    actions: BTreeMap<u32, Action>,
    kinds: BTreeMap<u32, Kind>,
    clear_next: BTreeMap<u32, Option<u32>>,
    pose_stop: Option<(u32, Rc<Cell<u8>>, u8)>,
    events: Vec<String>,
    calls: Vec<(u32, u32, f32)>,
}
impl ActorLineSource<Request> for Fixture {
    fn manager_first(&mut self) -> Result<Option<u32>> {
        self.events.push("manager-first".into());
        Ok(self.first)
    }
    fn manager_item(&mut self, id: u32) -> Result<u32> {
        self.events.push(format!("item:{id}"));
        Ok(self.manager[&id].0)
    }
    fn manager_next(&mut self, id: u32) -> Result<Option<u32>> {
        self.events.push(format!("manager-next:{id}"));
        Ok(self.manager[&id].1)
    }
    fn item_first(&mut self, id: u32) -> Result<Option<u32>> {
        self.events.push(format!("item-first:{id}"));
        Ok(self.items.get(&id).copied().flatten())
    }
    fn component_next(&mut self, id: u32) -> Result<Option<u32>> {
        self.events.push(format!("next:{id}"));
        Ok(self.next.get(&id).copied().flatten())
    }
    fn component_flags(&mut self, id: u32) -> Result<u8> {
        self.events.push(format!("flags:{id}"));
        Ok(self.flags.get(&id).copied().unwrap_or(0))
    }
    fn component_bounds(&mut self, id: u32) -> Result<Bounds> {
        self.events.push(format!("bounds:{id}"));
        Ok(self.bounds[&id])
    }
    fn ordinary_first(&mut self, id: u32) -> Result<Option<u32>> {
        self.events.push(format!("ordinary:{id}"));
        Ok(self.ordinary.get(&id).copied().flatten())
    }
    fn script_active(&mut self, id: u32) -> Result<u8> {
        self.events.push(format!("active:{id}"));
        Ok(self.active.get(&id).copied().unwrap_or(0))
    }
    fn script_first(&mut self, id: u32) -> Result<Option<u32>> {
        self.events.push(format!("nested:{id}"));
        Ok(self.nested.get(&id).copied().flatten())
    }
    fn pose(&mut self, id: u32, parent: &[f32; 16], context: &mut u32) -> Result<[f32; 16]> {
        self.events
            .push(format!("pose:{id}:{context}:{}", parent[12]));
        if let Some((target, stop, value)) = &self.pose_stop
            && *target == id
        {
            stop.set(*value);
        }
        *context |= self.contexts.get(&id).copied().unwrap_or(0);
        Ok(self.poses.get(&id).copied().unwrap_or(IDENTITY))
    }
    fn clear_pose(&mut self, id: u32) -> Result<()> {
        self.events.push(format!("clear:{id}"));
        if let Some(next) = self.clear_next.get(&id) {
            self.next.insert(id, *next);
        }
        Ok(())
    }
    fn stop_first(&mut self, request: &mut Request) -> Result<u8> {
        self.events.push("stop".into());
        Ok(request.stop.get())
    }
    fn hit(&mut self, request: &mut Request) -> Result<bool> {
        self.events.push("hit".into());
        Ok(request.hit)
    }
    fn world_segment(&mut self, _: &mut Request) -> Result<([f32; 3], [f32; 3])> {
        self.events.push("world-segment".into());
        Ok(([0.; 3], [1., 0., 0.]))
    }
    fn dispatch(
        &mut self,
        id: u32,
        parent: &[f32; 16],
        request: &mut Request,
        context: u32,
        budget: &mut ActorBudget,
    ) -> Result<()> {
        self.events.push(format!("dispatch:{id}"));
        self.calls.push((id, context, parent[12]));
        let action = self.actions.get(&id).copied().unwrap_or_default();
        if action.fail {
            anyhow::bail!("authored dispatch failure");
        }
        if let Some(hit) = action.hit {
            request.hit = hit;
        }
        if let Some(stop) = action.stop {
            request.stop.set(stop);
        }
        if let Some(next) = action.next {
            self.next.insert(id, next);
        }
        match self.kinds.get(&id).copied() {
            Some(Kind::Script) => script(self, id, parent, request, context, budget),
            Some(Kind::Children) => walk_children(self, id, parent, request, context, budget),
            None => Ok(()),
        }
    }
}
fn budget() -> ActorBudget {
    ActorBudget::new(ActorLimits::default()).unwrap()
}
fn translated(x: f32) -> [f32; 16] {
    let mut matrix = IDENTITY;
    matrix[12] = x;
    matrix
}
fn event(f: &Fixture, name: &str) -> usize {
    f.events.iter().position(|value| value == name).unwrap()
}

#[test]
fn manager_keeps_order_duplicates_and_later_items_after_hits_and_excludes_exact_identity() {
    let mut f = Fixture {
        first: Some(100),
        ..Fixture::default()
    };
    for (link, item, next) in [
        (100, 1, Some(200)),
        (200, 2, Some(300)),
        (300, 3, Some(400)),
        (400, 1, None),
    ] {
        f.manager.insert(link, (item, next));
    }
    f.items.insert(1, Some(10));
    f.items.insert(2, Some(20));
    f.actions.insert(
        10,
        Action {
            hit: Some(true),
            ..Action::default()
        },
    );
    let mut request = Request::default();
    request.stop.set(1);
    let mut work = budget();
    manager(&mut f, &mut request, Some(3), &mut work).unwrap();
    assert_eq!(f.calls, [(10, 0, 0.), (20, 0, 0.), (10, 0, 0.)]);
    assert!(!f.events.contains(&"item-first:3".into()));
    assert!(!f.events.contains(&"clear:3".into()));
    assert!(event(&f, "clear:1") < event(&f, "manager-next:100"));
    assert_eq!(
        (
            work.stats.items_walked,
            work.stats.excluded_items,
            work.stats.item_stops
        ),
        (3, 1, 3)
    );
}

#[test]
fn empty_item_reads_no_pose_or_request_but_manager_still_clears_it() {
    let mut f = Fixture {
        first: Some(1),
        ..Fixture::default()
    };
    f.manager.insert(1, (9, None));
    manager(&mut f, &mut Request::default(), None, &mut budget()).unwrap();
    assert_eq!(
        f.events,
        [
            "manager-first",
            "item:1",
            "item-first:9",
            "clear:9",
            "manager-next:1"
        ]
    );
}

#[test]
fn bounds_pose_context_is_sticky_and_dispatch_parent_remains_item_pose() {
    let mut f = Fixture::default();
    f.items.insert(1, Some(10));
    f.next.insert(10, Some(11));
    f.contexts.insert(1, 1);
    f.contexts.insert(10, 0x80);
    f.poses.insert(1, translated(4.));
    f.poses.insert(10, translated(100.));
    f.flags.insert(10, 0x40);
    f.bounds.insert(
        10,
        Bounds {
            minimum: [0., 0., 0., f32::NAN],
            maximum: [1., 1., 1., f32::NAN],
        },
    );
    let mut request = Request {
        hit: true,
        ..Request::default()
    };
    request.stop.set(1);
    let mut work = budget();
    walk_item(&mut f, 1, &IDENTITY, &mut request, &mut work).unwrap();
    assert_eq!(f.calls, [(11, 0x81, 4.)]);
    assert_eq!(
        (work.stats.bounds_tests, work.stats.bounds_rejected),
        (1, 1)
    );
    assert!(event(&f, "bounds:10") < event(&f, "pose:10:1:4"));
    assert!(event(&f, "clear:10") < event(&f, "next:10"));
    assert!(!f.events.contains(&"next:11".into()));
    assert_eq!(
        f.events
            .iter()
            .filter(|value| value.as_str() == "hit")
            .count(),
        1
    );
}

#[test]
fn cached_stop_and_next_loads_preserve_callback_mutations() {
    let mut f = Fixture::default();
    f.items.insert(1, Some(10));
    f.next.insert(10, Some(11));
    f.actions.insert(
        10,
        Action {
            hit: Some(true),
            stop: Some(1),
            next: Some(Some(12)),
            fail: false,
        },
    );
    let mut request = Request::default();
    walk_item(&mut f, 1, &IDENTITY, &mut request, &mut budget()).unwrap();
    assert_eq!(
        f.calls.iter().map(|call| call.0).collect::<Vec<_>>(),
        [10, 12]
    );
    assert!(!f.events.iter().any(|value| value == "hit"));
    // Item captures after pose, while Script captures before the same mutation.
    let mut f = Fixture::default();
    f.items.insert(1, Some(10));
    f.next.insert(10, Some(11));
    let mut request = Request {
        hit: true,
        ..Request::default()
    };
    f.pose_stop = Some((1, request.stop.clone(), 1));
    walk_item(&mut f, 1, &IDENTITY, &mut request, &mut budget()).unwrap();
    assert_eq!(f.calls.len(), 1);
    let mut f = Fixture::default();
    f.active.insert(1, 1);
    f.nested.insert(1, Some(10));
    f.next.insert(10, Some(11));
    let mut request = Request {
        hit: true,
        ..Request::default()
    };
    f.pose_stop = Some((1, request.stop.clone(), 1));
    script(&mut f, 1, &IDENTITY, &mut request, 0, &mut budget()).unwrap();
    assert_eq!(f.calls.len(), 2);
    assert!(!f.events.contains(&"clear:1".into()));
}

#[test]
fn ordinary_stop_clears_current_and_remaining_using_next_after_each_clear() {
    let mut f = Fixture::default();
    f.ordinary.insert(1, Some(10));
    f.next.insert(10, Some(11));
    f.clear_next.insert(10, Some(12));
    f.next.insert(12, None);
    let mut request = Request {
        hit: true,
        ..Request::default()
    };
    request.stop.set(0x80);
    let mut work = budget();
    walk_children(&mut f, 1, &translated(3.), &mut request, 0x82, &mut work).unwrap();
    assert_eq!(f.calls, [(10, 0x82, 3.)]);
    assert!(f.events.contains(&"clear:10".into()));
    assert!(f.events.contains(&"clear:12".into()));
    assert!(!f.events.contains(&"clear:11".into()));
    assert_eq!(work.stats.child_stops, 1);
}

#[test]
fn script_inactive_is_lazy_and_nested_stop_clears_only_script() {
    let mut f = Fixture::default();
    script(
        &mut f,
        1,
        &IDENTITY,
        &mut Request::default(),
        7,
        &mut budget(),
    )
    .unwrap();
    assert_eq!(f.events, ["active:1"]);
    f.events.clear();
    f.active.insert(1, 1);
    f.nested.insert(1, Some(10));
    f.next.insert(10, Some(11));
    f.ordinary.insert(1, Some(20));
    let mut request = Request {
        hit: true,
        ..Request::default()
    };
    request.stop.set(1);
    script(&mut f, 1, &IDENTITY, &mut request, 7, &mut budget()).unwrap();
    assert_eq!(f.calls, [(10, 7, 0.)]);
    assert!(f.events.contains(&"clear:1".into()));
    assert!(!f.events.contains(&"next:10".into()));
    assert!(!f.events.contains(&"ordinary:1".into()));
}

#[test]
fn item_dispatched_script_uses_its_own_pose_without_leaking_context_to_siblings() {
    let mut f = Fixture::default();
    f.items.insert(1, Some(10));
    f.next.insert(10, Some(11));
    f.kinds.insert(10, Kind::Script);
    f.active.insert(10, 1);
    f.nested.insert(10, Some(30));
    f.contexts.insert(1, 1);
    f.contexts.insert(10, 0x80);
    f.poses.insert(1, translated(4.));
    f.poses.insert(10, translated(9.));
    let mut work = budget();
    walk_item(&mut f, 1, &IDENTITY, &mut Request::default(), &mut work).unwrap();
    // The Script pose parent is the item pose; its nested child sees the Script
    // pose and the Script-local context, while the item sibling keeps 1.
    assert!(f.events.contains(&"pose:10:1:4".into()));
    assert_eq!(f.calls, [(10, 1, 4.), (30, 0x81, 9.), (11, 1, 4.)]);
    assert_eq!(work.stats.maximum_depth, 4);
}

#[test]
fn nested_then_ordinary_children_preserve_lists_and_recheck_ordinary_head() {
    let mut f = Fixture::default();
    f.active.insert(1, 1);
    f.contexts.insert(1, 0x80);
    f.nested.insert(1, Some(10));
    f.ordinary.insert(1, Some(10));
    script(
        &mut f,
        1,
        &IDENTITY,
        &mut Request::default(),
        3,
        &mut budget(),
    )
    .unwrap();
    assert_eq!(f.calls, [(10, 0x83, 0.), (10, 0x83, 0.)]);
    assert_eq!(
        f.events
            .iter()
            .filter(|value| value.as_str() == "ordinary:1")
            .count(),
        2
    );
}

#[test]
fn cycles_depth_and_callback_errors_return_errors_without_fake_cleanup() {
    let mut f = Fixture {
        first: Some(1),
        ..Fixture::default()
    };
    f.manager.insert(1, (9, Some(1)));
    let mut work = ActorBudget::new(ActorLimits {
        linked_visits: 3,
        ..ActorLimits::default()
    })
    .unwrap();
    assert!(
        manager(&mut f, &mut Request::default(), Some(9), &mut work)
            .unwrap_err()
            .to_string()
            .contains("linked-visit")
    );
    let mut f = Fixture::default();
    f.ordinary.insert(1, Some(1));
    f.kinds.insert(1, Kind::Children);
    let mut work = ActorBudget::new(ActorLimits {
        depth: 4,
        ..ActorLimits::default()
    })
    .unwrap();
    assert!(
        walk_children(&mut f, 1, &IDENTITY, &mut Request::default(), 0, &mut work)
            .unwrap_err()
            .to_string()
            .contains("depth")
    );
    assert_eq!(work.depth, 0);
    let mut f = Fixture {
        first: Some(1),
        ..Fixture::default()
    };
    f.manager.insert(1, (9, None));
    f.items.insert(9, Some(10));
    f.actions.insert(
        10,
        Action {
            fail: true,
            ..Action::default()
        },
    );
    assert!(manager(&mut f, &mut Request::default(), None, &mut budget()).is_err());
    assert!(!f.events.contains(&"clear:9".into()));
    assert!(!f.events.contains(&"manager-next:1".into()));
}
