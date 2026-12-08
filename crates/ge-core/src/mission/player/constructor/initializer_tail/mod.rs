//! PlayerNew initializer suffix after the animation preload helper returns.
//!
//! The source order is: selected-cache validity clear, the d08 predicate,
//! the game settings-slot binding, the shared state-cache reset, base/physics
//! flags, paired default vectors and markers, fourteen manager requests, five
//! RNG-backed selections with manager associations, then the final item bytes
//! and the initializer's literal return.
//!
//! This module owns only that ordering, the lazy predicate and the resumable
//! cursor. Every source effect goes through [`Target`], which the host binds to
//! the retained owners (base handler, reset, Shared allocations, item, physics,
//! resource manager and the shared source RNG). A provider may report
//! [`Step::Pending`] to pause at a genuine unresolved dependency; the cursor
//! then resumes at the same operation without repeating completed effects or
//! redrawing the RNG. Errors latch the reached prefix and forbid replay.
use anyhow::{Result, bail, ensure};

pub const MANAGER_REQUESTS: usize = 14;
pub const SELECTIONS: usize = 5;

/// Supplied initializer table read lazily from the retained DATA owner.
/// Keys are indexed by `start + drawn index`; bounds are checked at that read.
pub trait Table {
    fn key(&mut self, index: usize) -> Result<u32>;
    fn start(&mut self, selection: usize) -> Result<u32>;
    fn count(&mut self, selection: usize) -> Result<u32>;
}

/// Outcome of one provider-backed source operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<T> {
    Done(T),
    /// The actual provider is not yet available; nothing was written.
    Pending(&'static str),
}

/// Predicate input fields, read lazily in source order. `None` is an unknown
/// current value and pauses the predicate rather than defaulting to zero.
pub trait PredicateFields {
    fn byte_5e4(&mut self) -> Result<Option<u8>>;
    fn word_1024(&mut self) -> Result<Option<u32>>;
    fn byte_bd9(&mut self) -> Result<Option<u8>>;
    fn word_710(&mut self) -> Result<Option<u32>>;
    fn byte_d24(&mut self) -> Result<Option<u8>>;
}

/// Field read by the predicate, recorded in order for evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PredicateRead {
    Byte5e4(u8),
    Word1024(u32),
    ByteBd9(u8),
    Word710(u32),
    ByteD24(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PredicateOutcome {
    /// Raw low byte returned by the predicate, with the reads it performed.
    Returned {
        low_byte: u8,
        reads: Vec<PredicateRead>,
    },
    /// A required current field is unknown; reads up to that point are kept.
    Unknown { reads: Vec<PredicateRead> },
}

/// Source predicate: short-circuit reads exactly as the original branches.
pub fn evaluate_predicate(fields: &mut impl PredicateFields) -> Result<PredicateOutcome> {
    let mut reads = Vec::with_capacity(3);
    macro_rules! read {
        ($expr:expr, $variant:ident) => {
            match $expr? {
                Some(value) => {
                    reads.push(PredicateRead::$variant(value));
                    value
                }
                None => return Ok(PredicateOutcome::Unknown { reads }),
            }
        };
    }
    let flag = read!(fields.byte_5e4(), Byte5e4);
    let low_byte = if flag as i8 != 0 {
        let word = read!(fields.word_1024(), Word1024);
        if word != 0 {
            1
        } else {
            let byte = read!(fields.byte_bd9(), ByteBd9);
            u8::from(byte as i8 != 0)
        }
    } else {
        let mode = read!(fields.word_710(), Word710);
        match mode {
            0x0900_0765 | 0x0900_07a7 => 1,
            0x0900_0a8b | 0x0900_0b7a => read!(fields.byte_d24(), ByteD24),
            _ => 0,
        }
    };
    Ok(PredicateOutcome::Returned { low_byte, reads })
}

/// Narrow source effects. Each method performs one source operation on the
/// actual retained owner, or reports a genuine pending provider.
pub trait Target: PredicateFields {
    /// 800ff660: clear the selected transform-cache validity bytes.
    fn invalidate_selected_cache(&mut self) -> Result<Step<()>>;
    /// Store the d08 literal (only reached when the predicate is nonzero).
    fn store_d08_literal(&mut self) -> Result<()>;
    /// Store the typed game settings-slot-zero reference into base +94.
    fn bind_game_settings_slot(&mut self) -> Result<Step<()>>;
    /// 8012ba20: zero the shared state-cache payload and write row sentinels.
    fn reset_state_cache(&mut self) -> Result<Step<()>>;
    /// Literal base +1bc store.
    fn store_base_1bc(&mut self) -> Result<()>;
    /// Physics +8 |= 0x8000. Returns false when the actual physics is NULL.
    fn mark_physics(&mut self) -> Result<Step<bool>>;
    /// Paired vector `index` (0..3) at +1100/+1110/+1120: [MAX,MAX],[MAX,+0].
    fn store_default_vector(&mut self, index: usize) -> Result<()>;
    /// Ordered markers: 618=1, 1130=0, 1134=MAX, 114c=MAX.
    fn store_marker(&mut self, marker: Marker) -> Result<()>;
    /// 800e4070 manager request for supplied key `ordinal`.
    fn manager_request(&mut self, ordinal: usize, key: u32) -> Result<Step<()>>;
    /// Full 32-bit draw from the shared source RNG owner.
    fn draw_u32(&mut self) -> Result<u32>;
    /// Store selected key at +1138 + 4*selection.
    fn store_selection(&mut self, selection: usize, key: u32) -> Result<()>;
    /// 800e3480 manager association for the stored key.
    fn manager_associate(&mut self, selection: usize, key: u32) -> Result<Step<()>>;
    /// Item +168 = 2 then +169 = 0.
    fn store_item_final(&mut self) -> Result<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    Byte618,
    Byte1130,
    Word1134,
    Word114c,
}
pub const MARKERS: [Marker; 4] = [
    Marker::Byte618,
    Marker::Byte1130,
    Marker::Word1134,
    Marker::Word114c,
];
impl Marker {
    pub fn offset(self) -> u16 {
        match self {
            Self::Byte618 => 0x618,
            Self::Byte1130 => 0x1130,
            Self::Word1134 => 0x1134,
            Self::Word114c => 0x114c,
        }
    }
    pub fn value(self) -> u32 {
        match self {
            Self::Byte618 => 1,
            Self::Byte1130 => 0,
            Self::Word1134 | Self::Word114c => u32::MAX,
        }
    }
}

/// Paired lanes stored by each default vector, as F32 bit patterns.
pub fn default_vector_lanes() -> [u32; 4] {
    let max = f32::MAX.to_bits();
    [max, max, max, 0]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    ValidityClear,
    Predicate,
    GameBinding,
    StateCache,
    Base1bc,
    Physics,
    Vectors,
    Markers,
    ManagerRequests,
    Selections,
    FinalItem,
    Returned,
    Failed,
}

/// Per-selection cursor state; the draw is retained across pauses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub count: Option<u32>,
    pub draw: Option<u32>,
    pub index: Option<u32>,
    pub start: Option<u32>,
    pub key: Option<u32>,
    pub stored: bool,
    pub associated: bool,
}

#[derive(Debug)]
pub struct Pending {
    stage: Stage,
    predicate: Option<PredicateOutcome>,
    d08_written: bool,
    physics_present: Option<bool>,
    vectors: usize,
    markers: usize,
    requests: Vec<u32>,
    selections: [Selection; SELECTIONS],
    cursor: usize,
    pending: Option<&'static str>,
    failure: Option<String>,
}

impl Default for Pending {
    fn default() -> Self {
        Self::new()
    }
}

impl Pending {
    /// Starts only after the preload helper has actually returned; the host
    /// checks `preload::Pending::helper_returned()` before calling this.
    pub fn new() -> Self {
        Self {
            stage: Stage::ValidityClear,
            predicate: None,
            d08_written: false,
            physics_present: None,
            vectors: 0,
            markers: 0,
            requests: Vec::with_capacity(MANAGER_REQUESTS),
            selections: [Selection::default(); SELECTIONS],
            cursor: 0,
            pending: None,
            failure: None,
        }
    }

    /// Advances until return, a pending provider or an error. Errors latch.
    pub fn advance(&mut self, target: &mut impl Target, table: &mut impl Table) -> Result<()> {
        ensure!(
            self.stage != Stage::Failed,
            "initializer tail failed and cannot replay: {}",
            self.failure.as_deref().unwrap_or("unknown")
        );
        self.pending = None;
        match self.run(target, table) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.failure = Some(format!("{error:#}"));
                self.stage = Stage::Failed;
                Err(error)
            }
        }
    }

    fn pause(&mut self, reason: &'static str) -> Result<()> {
        self.pending = Some(reason);
        Ok(())
    }

    fn run(&mut self, target: &mut impl Target, table: &mut impl Table) -> Result<()> {
        loop {
            match self.stage {
                Stage::ValidityClear => match target.invalidate_selected_cache()? {
                    Step::Done(()) => self.stage = Stage::Predicate,
                    Step::Pending(r) => return self.pause(r),
                },
                Stage::Predicate => {
                    let outcome = evaluate_predicate(target)?;
                    let low = match &outcome {
                        PredicateOutcome::Returned { low_byte, .. } => *low_byte,
                        PredicateOutcome::Unknown { .. } => {
                            self.predicate = Some(outcome);
                            return self.pause("initializer_predicate_field_unknown");
                        }
                    };
                    self.predicate = Some(outcome);
                    if low as i8 != 0 {
                        target.store_d08_literal()?;
                        self.d08_written = true;
                    }
                    self.stage = Stage::GameBinding;
                }
                Stage::GameBinding => match target.bind_game_settings_slot()? {
                    Step::Done(()) => self.stage = Stage::StateCache,
                    Step::Pending(r) => return self.pause(r),
                },
                Stage::StateCache => match target.reset_state_cache()? {
                    Step::Done(()) => self.stage = Stage::Base1bc,
                    Step::Pending(r) => return self.pause(r),
                },
                Stage::Base1bc => {
                    target.store_base_1bc()?;
                    self.stage = Stage::Physics;
                }
                Stage::Physics => match target.mark_physics()? {
                    Step::Done(present) => {
                        self.physics_present = Some(present);
                        self.stage = Stage::Vectors;
                    }
                    Step::Pending(r) => return self.pause(r),
                },
                Stage::Vectors => {
                    while self.vectors < 3 {
                        target.store_default_vector(self.vectors)?;
                        self.vectors += 1;
                    }
                    self.stage = Stage::Markers;
                }
                Stage::Markers => {
                    while self.markers < MARKERS.len() {
                        target.store_marker(MARKERS[self.markers])?;
                        self.markers += 1;
                    }
                    self.stage = Stage::ManagerRequests;
                }
                Stage::ManagerRequests => {
                    while self.requests.len() < MANAGER_REQUESTS {
                        let ordinal = self.requests.len();
                        let key = table.key(ordinal)?;
                        match target.manager_request(ordinal, key)? {
                            Step::Done(()) => self.requests.push(key),
                            Step::Pending(r) => return self.pause(r),
                        }
                    }
                    self.stage = Stage::Selections;
                }
                Stage::Selections => {
                    while self.cursor < SELECTIONS {
                        if let Some(r) = self.select(self.cursor, target, table)? {
                            return self.pause(r);
                        }
                        self.cursor += 1;
                    }
                    self.stage = Stage::FinalItem;
                }
                Stage::FinalItem => {
                    target.store_item_final()?;
                    self.stage = Stage::Returned;
                }
                Stage::Returned | Stage::Failed => return Ok(()),
            }
        }
    }

    fn select(
        &mut self,
        i: usize,
        target: &mut impl Target,
        table: &mut impl Table,
    ) -> Result<Option<&'static str>> {
        let s = &mut self.selections[i];
        let count = match s.count {
            Some(count) => count,
            None => {
                let count = table.count(i)?;
                s.count = Some(count);
                count
            }
        };
        if s.index.is_none() {
            // Zero count takes index zero without consuming the RNG.
            let index = if count == 0 {
                0
            } else {
                let draw = target.draw_u32()?;
                s.draw = Some(draw);
                draw % count
            };
            s.index = Some(index);
        }
        if s.key.is_none() {
            let start = match s.start {
                Some(start) => start,
                None => {
                    let start = table.start(i)?;
                    s.start = Some(start);
                    start
                }
            };
            let slot = start
                .checked_add(s.index.expect("selection index"))
                .map(|n| n as usize);
            let Some(slot) = slot.filter(|&n| n < MANAGER_REQUESTS) else {
                bail!("initializer selection {i} key index exceeds the supplied table");
            };
            s.key = Some(table.key(slot)?);
        }
        let key = s.key.expect("selection key");
        if !s.stored {
            target.store_selection(i, key)?;
            s.stored = true;
        }
        if !s.associated {
            match target.manager_associate(i, key)? {
                Step::Done(()) => s.associated = true,
                Step::Pending(r) => return Ok(Some(r)),
            }
        }
        Ok(None)
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn predicate(&self) -> Option<&PredicateOutcome> {
        self.predicate.as_ref()
    }
    pub fn d08_written(&self) -> bool {
        self.d08_written
    }
    pub fn physics_present(&self) -> Option<bool> {
        self.physics_present
    }
    pub fn vectors_written(&self) -> usize {
        self.vectors
    }
    pub fn markers_written(&self) -> usize {
        self.markers
    }
    pub fn requested_keys(&self) -> &[u32] {
        &self.requests
    }
    pub fn selections(&self) -> &[Selection; SELECTIONS] {
        &self.selections
    }
    pub fn pending(&self) -> Option<&'static str> {
        self.pending
    }
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }
    /// The initializer's literal 1 return; present only after the final item
    /// bytes. It is not the constructor return or player publication.
    pub fn initializer_return(&self) -> Option<u32> {
        (self.stage == Stage::Returned).then_some(1)
    }
    pub fn dependency(&self) -> &'static str {
        match (self.stage, self.pending) {
            (Stage::Returned, _) => "player_constructor_tail",
            (Stage::Failed, _) => "player_initializer_tail_failed",
            (_, Some(reason)) => reason,
            _ => "player_initializer_tail",
        }
    }
    pub fn visit_state_words(&self, mut emit: impl FnMut(u32)) {
        emit(1);
        emit(self.stage as u32);
        match &self.predicate {
            None => emit(0),
            Some(PredicateOutcome::Unknown { reads }) => {
                emit(1);
                emit(reads.len() as u32);
            }
            Some(PredicateOutcome::Returned { low_byte, reads }) => {
                emit(2);
                emit(u32::from(*low_byte));
                emit(reads.len() as u32);
            }
        }
        emit(u32::from(self.d08_written));
        emit(self.physics_present.map_or(0, |p| 1 + u32::from(p)));
        emit(self.vectors as u32);
        emit(self.markers as u32);
        emit(self.requests.len() as u32);
        for key in &self.requests {
            emit(*key);
        }
        emit(self.cursor as u32);
        for s in &self.selections {
            for value in [s.count, s.draw, s.index, s.start, s.key] {
                emit(u32::from(value.is_some()));
                emit(value.unwrap_or(0));
            }
            emit(u32::from(s.stored));
            emit(u32::from(s.associated));
        }
    }
}

#[cfg(test)]
mod tests;
