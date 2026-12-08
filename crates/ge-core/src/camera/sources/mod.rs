//! Camera shake-source table (global 0x805e37d0): ten slots of 0x44 bytes,
//! cleared by 0x800e4db0, filled by 0x8025ea00, advanced once per app frame
//! by 0x8025eb30/0x800e4ca0 and sampled by 0x800e4b50 for the proximity
//! jitter.
//!
//! The table lives in zero-initialized storage, so a fresh table has no active
//! source. Who adds sources (script command 0x80019a80, preset lookup
//! 0x8025e910) is the caller's evidence; nothing here invents a shake.
use super::{PROXIMITY_SOURCE_COUNT, trig::below_or_unordered};

/// Opaque identity of a world item that owns a source (slot +0x14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceOwner(pub u64);

/// One slot, offsets relative to the active byte (table + 4 + index * 0x44).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShakeSlot {
    /// +0x00, compared with exactly 1 by the tick.
    pub active: bool,
    /// +0x04: percent / 100, clamped to at most 1.
    pub strength: f32,
    /// +0x08.
    pub elapsed: f32,
    /// +0x0c: decay + (attack + sustain).
    pub duration: f32,
    /// +0x10: envelope output of the last tick.
    pub current: f32,
    /// +0x14.
    pub owner: Option<SourceOwner>,
    /// +0x18..+0x24: last owner position (four raw lanes). Not written when a
    /// source is added, so a reused slot keeps its previous value.
    pub position: [f32; 4],
    /// +0x28: the owner left the world list.
    pub owner_lost: bool,
    /// +0x29: selected by this frame's proximity jitter; cleared by the tick.
    pub selected: bool,
    /// +0x2c..+0x3c.
    pub attack: f32,
    pub sustain: f32,
    pub decay: f32,
    pub inner_radius: f32,
    pub outer_radius: f32,
}

impl ShakeSlot {
    const ZERO: Self = Self {
        active: false,
        strength: 0.0,
        elapsed: 0.0,
        duration: 0.0,
        current: 0.0,
        owner: None,
        position: [0.0; 4],
        owner_lost: false,
        selected: false,
        attack: 0.0,
        sustain: 0.0,
        decay: 0.0,
        inner_radius: 0.0,
        outer_radius: 0.0,
    };
}

/// Arguments of 0x8025ea00 after the table and owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShakeRequest {
    pub percent: f32,
    pub attack: f32,
    pub sustain: f32,
    pub decay: f32,
    pub inner_radius: f32,
    pub outer_radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShakeSourceUnresolved {
    /// Every slot is active; the eviction scoring at 0x800e4ea8 is not
    /// reconstructed, so no slot is chosen.
    TableFull,
    /// A slot still names an owner whose current position was not supplied.
    OwnerPositionMissing(usize),
}

/// Per-frame tick inputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShakeTick {
    /// App state word +0xb8 equal to 4 skips the whole tick.
    pub app_state_four: bool,
    /// Global seconds step (sda 0x806e9e50).
    pub step: f32,
    /// Global multiplier (sda 0x806e9e64; initialized data 1.0).
    pub step_scale: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShakeSourceTable {
    slots: [ShakeSlot; PROXIMITY_SOURCE_COUNT],
}

impl ShakeSourceTable {
    /// Zero-initialized storage: every slot inactive with zero fields.
    pub fn zeroed() -> Self {
        Self {
            slots: [ShakeSlot::ZERO; PROXIMITY_SOURCE_COUNT],
        }
    }

    pub fn slots(&self) -> &[ShakeSlot; PROXIMITY_SOURCE_COUNT] {
        &self.slots
    }

    /// 0x800e4db0: clears only the ten active bytes.
    pub fn clear(&mut self) {
        for slot in &mut self.slots {
            slot.active = false;
        }
    }

    /// 0x8025ea00 with the free-slot search 0x800e4de0. Returns the written
    /// slot; a strength at or below zero writes the slot but leaves it
    /// inactive and does not store the owner.
    pub fn add(
        &mut self,
        owner: Option<SourceOwner>,
        request: ShakeRequest,
    ) -> Result<usize, ShakeSourceUnresolved> {
        let index = self
            .slots
            .iter()
            .position(|slot| !slot.active)
            .ok_or(ShakeSourceUnresolved::TableFull)?;
        let slot = &mut self.slots[index];
        let strength = request.percent / f32::from_bits(0x42c8_0000);
        slot.elapsed = 0.0;
        slot.attack = request.attack;
        slot.sustain = request.sustain;
        slot.decay = request.decay;
        slot.inner_radius = request.inner_radius;
        slot.outer_radius = request.outer_radius;
        slot.duration = request.decay + (request.attack + request.sustain);
        slot.current = 0.0;
        slot.strength = strength;
        // `cror lt|eq; bne`: only an ordered `<= 0` deactivates; NaN continues.
        if matches!(
            strength.partial_cmp(&0.0),
            Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
        ) {
            slot.active = false;
            return Ok(index);
        }
        // `ble` keeps an ordered value at or below one; NaN is replaced.
        if !matches!(
            strength.partial_cmp(&1.0),
            Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
        ) {
            slot.strength = 1.0;
        }
        slot.owner = owner;
        slot.active = true;
        Ok(index)
    }

    /// 0x8025eb30: advance every active slot in index order. `owner_position`
    /// answers the world-list membership test (0x8033cd30) with the owner's
    /// current position lanes, or `None` when it is no longer listed.
    pub fn tick(
        &mut self,
        tick: ShakeTick,
        owner_position: impl Fn(SourceOwner) -> Option<[f32; 4]>,
    ) {
        if tick.app_state_four {
            return;
        }
        for slot in &mut self.slots {
            if slot.active {
                advance_slot(slot, tick, &owner_position);
            }
        }
    }

    /// 0x800e4b50 for every slot: `None` for an inactive slot. `listener` is
    /// the listening item's position (`None` for a NULL item).
    pub fn proximity_intensities(
        &self,
        listener: Option<[f32; 4]>,
        owner_position: impl Fn(SourceOwner) -> Option<[f32; 4]>,
    ) -> Result<[Option<f32>; PROXIMITY_SOURCE_COUNT], ShakeSourceUnresolved> {
        let mut out = [None; PROXIMITY_SOURCE_COUNT];
        for (index, slot) in self.slots.iter().enumerate() {
            if slot.active {
                out[index] = Some(slot_intensity(slot, index, listener, &owner_position)?);
            }
        }
        Ok(out)
    }

    /// Byte +0x29 written by the proximity jitter for its chosen slot.
    pub fn mark_selected(&mut self, slot: usize) {
        if let Some(slot) = self.slots.get_mut(slot) {
            slot.selected = true;
        }
    }
}

impl Default for ShakeSourceTable {
    fn default() -> Self {
        Self::zeroed()
    }
}

fn advance_slot(
    slot: &mut ShakeSlot,
    tick: ShakeTick,
    owner_position: &impl Fn(SourceOwner) -> Option<[f32; 4]>,
) {
    slot.selected = false;
    slot.elapsed += tick.step * tick.step_scale;
    // `ble` continues only for an ordered elapsed at or below the duration.
    if !matches!(
        slot.elapsed.partial_cmp(&slot.duration),
        Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
    ) {
        slot.active = false;
        return;
    }
    if let Some(owner) = slot.owner {
        match owner_position(owner) {
            Some(position) => slot.position = position,
            None => {
                slot.owner_lost = true;
                slot.owner = None;
            }
        }
    }
    let elapsed = slot.elapsed;
    slot.current = if below_or_unordered(elapsed, slot.attack) {
        slot.strength * elapsed / slot.attack
    } else if below_or_unordered(elapsed, slot.attack + slot.sustain) {
        slot.strength
    } else {
        slot.strength * (slot.duration - elapsed) / slot.decay
    };
}

fn slot_intensity(
    slot: &ShakeSlot,
    index: usize,
    listener: Option<[f32; 4]>,
    owner_position: &impl Fn(SourceOwner) -> Option<[f32; 4]>,
) -> Result<f32, ShakeSourceUnresolved> {
    let Some(listener) = listener else {
        return Ok(slot.current);
    };
    let position = match slot.owner {
        Some(owner) => {
            owner_position(owner).ok_or(ShakeSourceUnresolved::OwnerPositionMissing(index))?
        }
        None if !slot.owner_lost => return Ok(slot.current),
        None => slot.position,
    };
    let d = [
        listener[0] - position[0],
        listener[1] - position[1],
        listener[2] - position[2],
    ];
    // ps_mul + ps_sum0 then a fused z term; the reciprocal square root
    // estimate and one refinement step are replaced by an exact root.
    let squared = d[2].mul_add(d[2], d[0] * d[0] + d[1] * d[1]);
    let distance = if squared == 0.0 { 0.0 } else { squared.sqrt() };
    if below_or_unordered(distance, slot.inner_radius) {
        return Ok(slot.current);
    }
    // `ble` keeps only an ordered distance at or below the outer radius.
    if !matches!(
        distance.partial_cmp(&slot.outer_radius),
        Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
    ) {
        return Ok(0.0);
    }
    let fraction = (distance - slot.inner_radius) / (slot.outer_radius - slot.inner_radius);
    Ok(slot.current * (1.0 - fraction))
}

#[cfg(test)]
mod tests;
