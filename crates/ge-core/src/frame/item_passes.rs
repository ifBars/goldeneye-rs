//! World item-handler passes of the in-mission world step.
//!
//! The source walks the world's intrusive item list four times:
//! 1. items whose handler class chain contains the action-scene handler are
//!    unlinked and re-inserted at the list head (traversal continues from the
//!    next pointer captured before the move);
//! 2. cut-scene handler items are updated;
//! 3. items that are neither cut-scene nor camera handlers are updated;
//! 4. camera handler items are updated last.
//!
//! An update is issued only when `(item.mask & frame_mask) == 0` and the item's
//! detached word is zero. Items with an unresolved handler class keep the plan
//! incomplete instead of being guessed into a pass.

/// Handler-class membership derived from an item's class chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandlerClass {
    ActionScene,
    CutScene,
    Camera,
    /// None of the three named handler classes is in the chain.
    Other,
    /// The class chain has not been resolved by its owner.
    Unresolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item<Id> {
    pub id: Id,
    pub class: HandlerClass,
    /// Update-suppression mask word compared against the frame mask.
    pub mask: u32,
    /// Nonzero detached word suppresses the update.
    pub detached: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    CutScene,
    Other,
    Camera,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan<Id> {
    /// List order after the action-scene relink pass.
    pub order: Vec<Id>,
    /// Ordered handler update calls.
    pub updates: Vec<(Pass, Id)>,
    /// Items whose class is unresolved; the plan omits them from every pass.
    pub unresolved: Vec<Id>,
}

impl<Id> Plan<Id> {
    pub fn complete(&self) -> bool {
        self.unresolved.is_empty()
    }
}

/// Builds the ordered calls for one world step. `list` is head-to-tail order.
/// Node identity is list position, so ids need not be unique.
pub fn plan<Id: Copy>(list: &[Item<Id>], frame_mask: u32) -> Plan<Id> {
    let mut order: Vec<usize> = (0..list.len()).collect();
    // Pass 1 visits nodes in their original order (the next pointer is read
    // before the move); each match is unlinked and inserted at the head.
    for (node, item) in list.iter().enumerate() {
        if item.class == HandlerClass::ActionScene
            && let Some(index) = order.iter().position(|&entry| entry == node)
        {
            order.remove(index);
            order.insert(0, node);
        }
    }
    let eligible = |item: &Item<Id>| item.mask & frame_mask == 0 && !item.detached;
    let mut updates = Vec::new();
    for pass in [Pass::CutScene, Pass::Other, Pass::Camera] {
        for &node in &order {
            let item = &list[node];
            if pass_of(item.class) == Some(pass) && eligible(item) {
                updates.push((pass, item.id));
            }
        }
    }
    let unresolved = order
        .iter()
        .map(|&node| &list[node])
        .filter(|item| item.class == HandlerClass::Unresolved)
        .map(|item| item.id)
        .collect();
    Plan {
        order: order.iter().map(|&node| list[node].id).collect(),
        updates,
        unresolved,
    }
}

/// The pass that updates a class; action-scene items are ordinary items.
fn pass_of(class: HandlerClass) -> Option<Pass> {
    match class {
        HandlerClass::CutScene => Some(Pass::CutScene),
        HandlerClass::Camera => Some(Pass::Camera),
        HandlerClass::ActionScene | HandlerClass::Other => Some(Pass::Other),
        HandlerClass::Unresolved => None,
    }
}
