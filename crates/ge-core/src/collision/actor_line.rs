//! Ordered actor manager/component scheduling over explicitly supplied state.
//! Virtual handlers and pose resolution are callbacks, not inferred primitives.
use super::{bounds::Bounds, line_bounds, world::StoredBounds};
use anyhow::{Result, ensure};
use serde::Serialize;

pub const IDENTITY: [f32; 16] = [
    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
];

/// IDs represent identities, not vector ordinals. List next pointers are loaded
/// after callbacks/clears. Snapshot adapters must explicitly supply immutable
/// membership and pose inputs; returned matrices do not emulate pointer aliases.
pub trait ActorLineSource<Request> {
    fn manager_first(&mut self) -> Result<Option<u32>>;
    fn manager_item(&mut self, link: u32) -> Result<u32>;
    fn manager_next(&mut self, link: u32) -> Result<Option<u32>>;
    fn item_first(&mut self, item: u32) -> Result<Option<u32>>;
    fn component_next(&mut self, component: u32) -> Result<Option<u32>>;
    fn component_flags(&mut self, component: u32) -> Result<u8>;
    fn component_bounds(&mut self, component: u32) -> Result<Bounds>;
    fn ordinary_first(&mut self, component: u32) -> Result<Option<u32>>;
    fn script_active(&mut self, component: u32) -> Result<u8>;
    fn script_first(&mut self, component: u32) -> Result<Option<u32>>;
    fn pose(&mut self, id: u32, parent: &[f32; 16], context: &mut u32) -> Result<[f32; 16]>;
    fn clear_pose(&mut self, id: u32) -> Result<()>;
    fn stop_first(&mut self, request: &mut Request) -> Result<u8>;
    fn hit(&mut self, request: &mut Request) -> Result<bool>;
    fn world_segment(&mut self, request: &mut Request) -> Result<([f32; 3], [f32; 3])>;
    /// Handler return registers are ignored; shared request mutation is semantic.
    /// A typed handler may recursively call these helpers with the same budget.
    fn dispatch(
        &mut self,
        id: u32,
        parent: &[f32; 16],
        request: &mut Request,
        context: u32,
        budget: &mut ActorBudget,
    ) -> Result<()>;
}
#[derive(Clone, Copy, Debug)]
pub struct ActorLimits {
    pub linked_visits: usize,
    pub virtual_calls: usize,
    pub depth: usize,
}
impl Default for ActorLimits {
    fn default() -> Self {
        Self {
            linked_visits: 1_000_000,
            virtual_calls: 1_000_000,
            depth: 64,
        }
    }
}
#[derive(Default, Debug, Serialize)]
pub struct ActorStats {
    /// Loop bodies over manager wrappers, components, nested/ordinary children,
    /// and stop cleanup. A child revisited for cleanup counts again.
    pub linked_visits: usize,
    pub virtual_calls: usize,
    pub items_walked: usize,
    pub excluded_items: usize,
    pub bounds_tests: usize,
    pub bounds_rejected: usize,
    pub pose_calls: usize,
    pub pose_clears: usize,
    pub item_stops: usize,
    pub child_stops: usize,
    pub script_stops: usize,
    pub maximum_depth: usize,
}
pub struct ActorBudget {
    limits: ActorLimits,
    depth: usize,
    pub stats: ActorStats,
}
impl ActorBudget {
    pub fn new(limits: ActorLimits) -> Result<Self> {
        ensure!(
            [limits.linked_visits, limits.virtual_calls]
                .into_iter()
                .all(|v| v > 0 && v <= 1_000_000)
                && limits.depth > 0
                && limits.depth <= 256,
            "invalid actor line work/depth budget"
        );
        Ok(Self {
            limits,
            depth: 0,
            stats: ActorStats::default(),
        })
    }
    fn scoped<T>(&mut self, operation: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        ensure!(
            self.depth < self.limits.depth,
            "actor line depth budget exhausted"
        );
        self.depth += 1;
        self.stats.maximum_depth = self.stats.maximum_depth.max(self.depth);
        let result = operation(self);
        self.depth -= 1;
        result
    }
    fn visit(&mut self) -> Result<()> {
        ensure!(
            self.stats.linked_visits < self.limits.linked_visits,
            "actor line linked-visit budget exhausted"
        );
        self.stats.linked_visits += 1;
        Ok(())
    }
}
fn pose<R, S: ActorLineSource<R>>(
    source: &mut S,
    id: u32,
    parent: &[f32; 16],
    context: &mut u32,
    budget: &mut ActorBudget,
) -> Result<[f32; 16]> {
    budget.stats.pose_calls += 1;
    source.pose(id, parent, context)
}
fn clear<R, S: ActorLineSource<R>>(
    source: &mut S,
    id: u32,
    budget: &mut ActorBudget,
) -> Result<()> {
    budget.stats.pose_clears += 1;
    source.clear_pose(id)
}
fn dispatch<R, S: ActorLineSource<R>>(
    source: &mut S,
    id: u32,
    parent: &[f32; 16],
    request: &mut R,
    context: u32,
    budget: &mut ActorBudget,
) -> Result<()> {
    ensure!(
        budget.stats.virtual_calls < budget.limits.virtual_calls,
        "actor line virtual-call budget exhausted"
    );
    budget.stats.virtual_calls += 1;
    budget.scoped(|budget| source.dispatch(id, parent, request, context, budget))
}

/// Visit every nonexcluded item in linked order, even when the request already
/// hit or stop-first is set. Each completed item walk is followed by its clear.
pub fn manager<R, S: ActorLineSource<R>>(
    source: &mut S,
    request: &mut R,
    excluded: Option<u32>,
    budget: &mut ActorBudget,
) -> Result<()> {
    budget.scoped(|budget| {
        let mut link = source.manager_first()?;
        while let Some(current) = link {
            budget.visit()?;
            let item = source.manager_item(current)?;
            if Some(item) == excluded {
                budget.stats.excluded_items += 1;
            } else {
                walk_item(source, item, &IDENTITY, request, budget)?;
                clear(source, item, budget)?;
            }
            link = source.manager_next(current)?;
        }
        Ok(())
    })
}

/// Item pose context starts at zero, remains sticky across bound-pose accesses,
/// and is passed by value to virtual handlers. An empty item reads nothing else.
pub fn walk_item<R, S: ActorLineSource<R>>(
    source: &mut S,
    item: u32,
    parent: &[f32; 16],
    request: &mut R,
    budget: &mut ActorBudget,
) -> Result<()> {
    budget.scoped(|budget| {
        budget.stats.items_walked += 1;
        let mut component = source.item_first(item)?;
        if component.is_none() {
            return Ok(());
        }
        let mut context = 0;
        let item_pose = pose(source, item, parent, &mut context, budget)?;
        let stop = source.stop_first(request)? != 0;
        while let Some(current) = component {
            budget.visit()?;
            if source.component_flags(current)? & 0x40 != 0 {
                // Copy bounds before the component pose callback changes state.
                let bounds = source.component_bounds(current)?;
                let matrix = pose(source, current, &item_pose, &mut context, budget)?;
                let transformed = bounds.transformed(&matrix)?;
                let (origin, delta) = source.world_segment(request)?;
                budget.stats.bounds_tests += 1;
                if !line_bounds::segment_overlaps(
                    StoredBounds {
                        minimum: transformed.minimum[..3].try_into().unwrap(),
                        maximum: transformed.maximum[..3].try_into().unwrap(),
                    },
                    origin,
                    delta,
                )? {
                    budget.stats.bounds_rejected += 1;
                    clear(source, current, budget)?;
                    component = source.component_next(current)?;
                    continue;
                }
            }
            // The dispatch parent stays the ITEM pose, including after a bounds
            // pose callback. A preexisting hit is examined only after this call.
            dispatch(source, current, &item_pose, request, context, budget)?;
            if stop && source.hit(request)? {
                budget.stats.item_stops += 1;
                return Ok(());
            }
            component = source.component_next(current)?;
        }
        Ok(())
    })
}

/// Ordinary +0x10 children: no pose/bounds/enable gate. On cached-stop plus hit,
/// clear the just-called child and every remaining sibling, without dispatching
/// those remaining siblings. Each next pointer is read after its clear.
pub fn walk_children<R, S: ActorLineSource<R>>(
    source: &mut S,
    owner: u32,
    parent: &[f32; 16],
    request: &mut R,
    context: u32,
    budget: &mut ActorBudget,
) -> Result<()> {
    budget.scoped(|budget| {
        let stop = source.stop_first(request)? != 0;
        let mut child = source.ordinary_first(owner)?;
        while let Some(current) = child {
            budget.visit()?;
            dispatch(source, current, parent, request, context, budget)?;
            if stop && source.hit(request)? {
                budget.stats.child_stops += 1;
                let mut remaining = Some(current);
                while let Some(current) = remaining {
                    budget.visit()?;
                    clear(source, current, budget)?;
                    remaining = source.component_next(current)?;
                }
                return Ok(());
            }
            child = source.component_next(current)?;
        }
        Ok(())
    })
}

/// Script active byte gates all work. Its +0x130 children precede ordinary
/// children; a nested stop clears only the Script itself and skips both tails.
pub fn script<R, S: ActorLineSource<R>>(
    source: &mut S,
    component: u32,
    parent: &[f32; 16],
    request: &mut R,
    mut context: u32,
    budget: &mut ActorBudget,
) -> Result<()> {
    budget.scoped(|budget| {
        if source.script_active(component)? == 0 {
            return Ok(());
        }
        // Unlike walk_item, the Script captures stop BEFORE its pose callback.
        let stop = source.stop_first(request)? != 0;
        let matrix = pose(source, component, parent, &mut context, budget)?;
        let mut child = source.script_first(component)?;
        while let Some(current) = child {
            budget.visit()?;
            dispatch(source, current, &matrix, request, context, budget)?;
            if stop && source.hit(request)? {
                budget.stats.script_stops += 1;
                clear(source, component, budget)?;
                return Ok(());
            }
            child = source.component_next(current)?;
        }
        // Native prechecks this pointer, then the ordinary helper reloads it
        // after capturing that helper's own stop byte.
        if source.ordinary_first(component)?.is_some() {
            walk_children(source, component, &matrix, request, context, budget)?;
        }
        Ok(())
    })
}

#[cfg(test)]
#[path = "../tests/collision_actor_line.rs"]
mod tests;
