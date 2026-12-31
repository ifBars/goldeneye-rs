//! Where enemies can fight from, as the level's rows give it: cover (kind a5),
//! open positions (a9) and the combat zones (b3) that limit how many enemies
//! use them. Choosing between the spots belongs to whoever plays the enemies.
use ge_core::mission::triggers::{
    TriggerId, TriggerKind,
    runtime::{Graph, NodeSeed},
};

use super::Volume;

const DEFAULT_RADIUS: f32 = 4.0;
const TWO_ENDS: u32 = 1;
const REACTS: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::game) struct Spot {
    /// The two ends of one cover share it.
    pub trigger: TriggerId,
    /// Row number in the source map.
    pub row: u16,
    /// False for a position in the open.
    pub cover: bool,
    /// Zero, or one for the second end. Where the ends lie from the row is not
    /// known, so both have its position.
    pub end: u8,
    pub position: [f32; 3],
    /// Radians; zero looks along +Z.
    pub facing: f32,
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(in crate::game) struct Zone {
    pub trigger: TriggerId,
    pub position: [f32; 3],
    /// The most enemies that may use its spots at once.
    pub limit: u32,
    /// Its enemies react to the player being inside it.
    pub reacts: bool,
    /// Indices into [`Cover::spots`].
    pub spots: Vec<usize>,
    /// Character rows that stand in it. The original's own rule for this was
    /// not looked at.
    pub enemies: Vec<TriggerId>,
}

/// All of it, found once when the level is loaded. The indices never change.
#[derive(Debug, Clone, Default, PartialEq)]
pub(in crate::game) struct Cover {
    pub spots: Vec<Spot>,
    pub zones: Vec<Zone>,
}

/// Which spots and zones are enabled now, by index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::game) struct Enabled {
    pub spots: Vec<bool>,
    pub zones: Vec<bool>,
}

fn contains(volume: &Volume, point: [f32; 3]) -> bool {
    match (&volume.shape, volume.radius_squared) {
        (Some(shape), _) => shape.contains(point) == Some(true),
        (None, Some(radius)) => {
            let offset: [f32; 3] = std::array::from_fn(|i| point[i] - volume.position[i]);
            offset.iter().map(|part| part * part).sum::<f32>() <= radius
        }
        (None, None) => false,
    }
}

impl Cover {
    pub(super) fn new(seeds: &[NodeSeed], volumes: &super::Volumes) -> Self {
        let mut spots = Vec::new();
        for seed in seeds {
            let (cover, radius) = match seed.kind {
                TriggerKind::CoverA5 => (true, seed.numeric[3] as i32 as f32),
                TriggerKind::PositionA9 => (false, seed.numeric[1] as i32 as f32 * 0.1),
                _ => continue,
            };
            let volume = &volumes[&seed.id];
            let ends = 1 + u8::from(cover && seed.numeric[0] & TWO_ENDS != 0);
            spots.extend((0..ends).map(|end| Spot {
                trigger: seed.id,
                row: volume.row,
                cover,
                end,
                position: volume.position,
                facing: volume.yaw,
                radius: if radius == 0.0 {
                    DEFAULT_RADIUS
                } else {
                    radius
                },
            }));
        }
        // A zone inside another only lends it its volume.
        let all = seeds.iter();
        let zones: Vec<_> = all
            .filter(|seed| seed.kind == TriggerKind::ZoneB3)
            .collect();
        let is_zone = |id: &TriggerId| zones.iter().any(|zone| zone.id == *id);
        let parent = |seed: &NodeSeed| seed.parent.filter(is_zone);
        let tops = zones.iter().filter(|seed| parent(seed).is_none());
        let zones = tops.map(|top| {
            let children = zones.iter().filter(|seed| parent(seed) == Some(top.id));
            let mut areas: Vec<_> = children.map(|child| &volumes[&child.id]).collect();
            let own = &volumes[&top.id];
            if areas.is_empty() {
                areas.push(own);
            }
            let inside = |point| areas.iter().any(|area| contains(area, point));
            let held = spots.iter().enumerate();
            Zone {
                trigger: top.id,
                position: own.position,
                limit: top.numeric[1],
                reacts: top.numeric[2] & REACTS != 0,
                spots: held
                    .filter(|(_, spot)| inside(spot.position))
                    .map(|(index, _)| index)
                    .collect(),
                enemies: seeds
                    .iter()
                    .filter(|seed| seed.kind == TriggerKind::Actor12)
                    .filter(|seed| inside(volumes[&seed.id].position))
                    .map(|seed| seed.id)
                    .collect(),
            }
        });
        let zones = zones.collect();
        Self { spots, zones }
    }

    pub(super) fn enabled(&self, graph: &Graph) -> Enabled {
        let active = |id| graph.get(id).is_some_and(|node| node.is_active());
        Enabled {
            spots: self.spots.iter().map(|spot| active(spot.trigger)).collect(),
            zones: self.zones.iter().map(|zone| active(zone.trigger)).collect(),
        }
    }
}
