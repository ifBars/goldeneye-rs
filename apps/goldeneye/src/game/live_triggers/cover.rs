//! Where enemies can fight from, as the level's rows give it: cover (kind a5),
//! open positions (a9) and the combat zones (b3) that limit how many enemies
//! use them. Choosing between the spots belongs to whoever plays the enemies.
use std::collections::HashMap;

use ge_core::mission::triggers::{
    TriggerId, TriggerKind,
    runtime::{Graph, Link, NodeSeed},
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
    /// Zero, or one for the second end. Both have the row's position for now:
    /// the original finds the ends on the level's edge lines near it.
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
    /// Character rows that link to it. While it is enabled it is theirs, and
    /// no other enemy may use it.
    pub enemies: Vec<TriggerId>,
    /// The triggers whose volumes it consists of.
    areas: Vec<TriggerId>,
}

/// What a character's row links to. An enemy without a zone of its own uses the
/// nearest one that contains it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::game) struct Post {
    /// Index into [`Cover::zones`].
    pub zone: Option<usize>,
    /// Its first cover and first open position, as indices into
    /// [`Cover::spots`]. A cover with two ends gives the first.
    pub cover: Option<usize>,
    pub position: Option<usize>,
}

/// All of it, found once when the level is loaded. The indices never change.
#[derive(Debug, Clone, Default, PartialEq)]
pub(in crate::game) struct Cover {
    pub spots: Vec<Spot>,
    pub zones: Vec<Zone>,
    /// By character row, for those that link to any.
    pub posts: HashMap<TriggerId, Post>,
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
            let mut areas: Vec<_> = children.map(|child| child.id).collect();
            if areas.is_empty() {
                areas.push(top.id);
            }
            let inside = |point| areas.iter().any(|area| contains(&volumes[area], point));
            let held = spots.iter().enumerate();
            Zone {
                trigger: top.id,
                position: volumes[&top.id].position,
                limit: top.numeric[1],
                reacts: top.numeric[2] & REACTS != 0,
                spots: held
                    .filter(|(_, spot)| inside(spot.position))
                    .map(|(index, _)| index)
                    .collect(),
                enemies: Vec::new(),
                areas,
            }
        });
        let mut zones: Vec<_> = zones.collect();
        let mut posts = HashMap::new();
        for seed in seeds {
            if seed.kind != TriggerKind::Actor12 {
                continue;
            }
            let links = seed.links.iter().filter_map(|link| match link {
                Link::Trigger(id) => Some(*id),
                _ => None,
            });
            let spot = |cover: bool| {
                let mut found = links.clone().filter_map(|id| {
                    let mut all = spots.iter();
                    all.position(|spot| spot.trigger == id && spot.cover == cover)
                });
                found.next()
            };
            let mut own = links.clone().filter_map(|id| {
                let mut all = zones.iter();
                all.position(|zone| zone.trigger == id || zone.areas.contains(&id))
            });
            let post = Post {
                zone: own.next(),
                cover: spot(true),
                position: spot(false),
            };
            if let Some(zone) = post.zone {
                zones[zone].enemies.push(seed.id);
            }
            if post != Post::default() {
                posts.insert(seed.id, post);
            }
        }
        Self {
            spots,
            zones,
            posts,
        }
    }

    pub(super) fn zone_contains(
        &self,
        zone: usize,
        point: [f32; 3],
        volumes: &super::Volumes,
    ) -> bool {
        let areas = self.zones.get(zone).map_or(&[][..], |zone| &zone.areas);
        areas.iter().any(|area| contains(&volumes[area], point))
    }

    pub(super) fn enabled(&self, graph: &Graph) -> Enabled {
        let active = |id| graph.get(id).is_some_and(|node| node.is_active());
        Enabled {
            spots: self.spots.iter().map(|spot| active(spot.trigger)).collect(),
            zones: self.zones.iter().map(|zone| active(zone.trigger)).collect(),
        }
    }
}
