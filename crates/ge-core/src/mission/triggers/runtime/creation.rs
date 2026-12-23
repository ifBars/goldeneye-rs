//! Event 0x100 posted to a registered trigger's own script, outside the world
//! pass (phase 21 does this through the StartPoint virtual 0x8003f1a0).
//!
//! The graph holds only the triggers the script can reach through links and
//! parents. Changed runtime words are written back to the registry, which a
//! later graph is seeded from.
use std::collections::BTreeSet;

use anyhow::{Result, bail, ensure};

use super::{Graph, Host, Kinds, Link, NodeSeed, PassReport, Runtime, flags};
use crate::mission::trigger_scripts::{CreateGate, Program, Vm};
use crate::mission::triggers::{Registry, TriggerId};

/// The script system's creation gate 0x801755a0. It handles only StartPoint
/// triggers: a linked PlayerBasic item and the requested StartPoint identity
/// run the creation state at once, anything else refuses it.
pub fn creation_gate(
    start_point: bool,
    player_linked: bool,
    trigger_identity: u32,
    requested: u32,
) -> CreateGate {
    if !start_point {
        CreateGate::NotHandled
    } else if player_linked && trigger_identity == requested {
        CreateGate::Immediate
    } else {
        CreateGate::Refused
    }
}

/// The post's report and the script instance it ran in.
#[derive(Debug)]
pub struct Creation {
    pub report: PassReport,
    pub script: Option<Box<Vm>>,
}

/// Seeds for `id` and everything its links and parents reach, in registration
/// order.
fn reachable(registry: &Registry, id: TriggerId) -> Result<Vec<NodeSeed>> {
    let mut found = BTreeSet::new();
    let mut open = vec![id];
    while let Some(next) = open.pop() {
        if !found.insert(next.get()) {
            continue;
        }
        let seed = NodeSeed::from_trigger(registry.trigger(next)?)?;
        open.extend(seed.links.iter().filter_map(|link| match link {
            Link::Trigger(target) => Some(*target),
            Link::Null | Link::Blocked { .. } => None,
        }));
        open.extend(seed.parent);
    }
    found
        .into_iter()
        .map(|raw| NodeSeed::from_trigger(registry.trigger(TriggerId::new(raw)?)?))
        .collect()
}

/// 0x803acee0(script, 0x100) for trigger `id` running `program`.
pub fn post_creation_event(
    registry: &mut Registry,
    id: TriggerId,
    program: Program,
    host: &mut dyn Host,
) -> Result<Creation> {
    let seeds = reachable(registry, id)?;
    let ids: Vec<TriggerId> = seeds.iter().map(|seed| seed.id).collect();
    ensure!(ids.contains(&id), "creation event lost its trigger");
    let mut runtime = Runtime::new(Graph::new(seeds)?, Kinds::tutorial());
    let report = runtime.post_creation_event(host, id, program);
    // Writes made before a stop are kept.
    for target in ids {
        let node = runtime.graph().require(target)?;
        let old = registry.trigger(target)?;
        let was_active = NodeSeed::from_trigger(old)?.starts_active();
        if was_active != node.is_active() {
            bail!("creation event changed a trigger's activation, which has no owner here");
        }
        let state = (node.state() & !flags::state::ACTIVE)
            | (old.runtime_flags_raw() & flags::state::ACTIVE);
        registry.store_runtime_words(
            target,
            node.header(),
            state,
            [node.mode_byte(), node.variant_byte()],
        )?;
    }
    Ok(Creation {
        script: runtime.graph().require(id)?.script().cloned().map(Box::new),
        report,
    })
}
