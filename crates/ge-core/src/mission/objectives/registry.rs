use anyhow::{Result, ensure};

use super::token::{OBJECTIVE_PREFIX, typed_token};

/// Notice token announced after a successful activation of a row whose flag
/// byte is zero. Raw identifier only; its text lives in the string resource.
pub const ACTIVATED_NOTICE_TOKEN: u32 = 0x4300_1563;
/// Notice token announced after a successful completion write.
pub const COMPLETED_NOTICE_TOKEN: u32 = 0x4300_0cc4;
/// Notice token announced after a successful failure write.
pub const FAILED_NOTICE_TOKEN: u32 = 0x4300_0cc5;

/// Raw source row, as supplied by the host's checked asset reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectiveRow {
    pub key: u32,
    pub level_resource_raw: u32,
    pub title_text_raw: u32,
    pub detail_text_raw: u32,
    pub hint_raw: u32,
    pub flag_raw: u8,
    pub difficulty_raw: u8,
    pub state_raw: u16,
}

/// A retained runtime record: the copied row plus its mutable state word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectiveRecord {
    pub row: ObjectiveRow,
    pub state: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diagnostic {
    /// A later arrival with an existing key; the first record is retained.
    DuplicateKey(u32),
    /// A lookup that found no record (native prints and continues).
    MissingKey(u32),
    /// The objectives resource could not be loaded.
    ResourceMissing,
    /// The resource loaded but its sheet was absent.
    SheetMissing,
}

/// What the host found when it attempted the source load.
#[derive(Debug, Clone, Copy)]
pub enum LoadSource<'a> {
    ResourceMissing,
    SheetMissing,
    Rows(&'a [ObjectiveRow]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOutcome {
    /// Records already existed: the source is not reread, all states reset.
    ResetExisting,
    /// Rows were inserted (duplicates rejected), then all states reset.
    Loaded { inserted: usize, duplicates: usize },
    /// Sheet absent: diagnostic only, existing states still reset; success.
    SheetMissing,
    /// Resource absent: failure, no reset and no change.
    ResourceMissing,
}

impl LoadOutcome {
    /// The native loader's boolean return.
    pub fn succeeded(self) -> bool {
        !matches!(self, Self::ResourceMissing)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetOutcome {
    Written,
    /// The row's difficulty byte exceeds the active byte; nothing is written.
    DifficultyGated,
    Missing,
}

/// Objective-state command operations (raw op word). Unknown values are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    SetState(u32, u16),
    ResetAll,
    Unknown(u32),
}

impl Command {
    pub fn from_raw(op: u32, key: u32) -> Self {
        match op {
            0..=3 => Self::SetState(key, op as u16),
            0x7f => Self::ResetAll,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandOutcome {
    pub set: Option<SetOutcome>,
    /// Text token the native handler would announce through the local user.
    pub notice: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct ObjectiveRegistry {
    records: Vec<ObjectiveRecord>,
    capacity: usize,
    diagnostics: Vec<Diagnostic>,
    diagnostic_limit: usize,
}

impl ObjectiveRegistry {
    /// `capacity` and `diagnostic_limit` are host budgets, not source counts.
    pub fn new(capacity: usize, diagnostic_limit: usize) -> Self {
        Self {
            records: Vec::new(),
            capacity,
            diagnostics: Vec::new(),
            diagnostic_limit,
        }
    }

    pub fn records(&self) -> &[ObjectiveRecord] {
        &self.records
    }

    /// Bounded diagnostic history; older entries are retained, newer dropped.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    fn note(&mut self, diagnostic: Diagnostic) {
        if self.diagnostics.len() < self.diagnostic_limit {
            self.diagnostics.push(diagnostic);
        }
    }

    /// Native load entry. Populated registries are reset rather than reread.
    pub fn load(&mut self, source: LoadSource<'_>) -> Result<LoadOutcome> {
        if !self.records.is_empty() {
            self.reset_all();
            return Ok(LoadOutcome::ResetExisting);
        }
        let outcome = match source {
            LoadSource::ResourceMissing => {
                self.note(Diagnostic::ResourceMissing);
                return Ok(LoadOutcome::ResourceMissing);
            }
            LoadSource::SheetMissing => {
                self.note(Diagnostic::SheetMissing);
                LoadOutcome::SheetMissing
            }
            LoadSource::Rows(rows) => {
                let (mut inserted, mut duplicates) = (0, 0);
                for row in rows {
                    if self.insert(*row)? {
                        inserted += 1;
                    } else {
                        duplicates += 1;
                    }
                }
                LoadOutcome::Loaded {
                    inserted,
                    duplicates,
                }
            }
        };
        self.reset_all();
        Ok(outcome)
    }

    /// Sorted insertion at the binary-search position; a duplicate key keeps
    /// the first record and records a diagnostic. The row's serialized state
    /// word is copied; the load path resets it afterwards.
    pub fn insert(&mut self, row: ObjectiveRow) -> Result<bool> {
        match self.search(row.key) {
            Ok(_) => {
                self.note(Diagnostic::DuplicateKey(row.key));
                Ok(false)
            }
            Err(at) => {
                ensure!(
                    self.records.len() < self.capacity,
                    "objective registry capacity exhausted"
                );
                self.records.insert(
                    at,
                    ObjectiveRecord {
                        row,
                        state: row.state_raw,
                    },
                );
                Ok(true)
            }
        }
    }

    fn search(&self, key: u32) -> std::result::Result<usize, usize> {
        self.records
            .binary_search_by(|record| record.row.key.cmp(&key))
    }

    /// Lookup with the native miss diagnostic.
    pub fn find(&mut self, key: u32) -> Option<ObjectiveRecord> {
        match self.search(key) {
            Ok(at) => Some(self.records[at]),
            Err(_) => {
                self.note(Diagnostic::MissingKey(key));
                None
            }
        }
    }

    /// Missing keys report state zero after a diagnostic, as the native getter.
    pub fn state(&mut self, key: u32) -> u16 {
        self.find(key).map_or(0, |record| record.state)
    }

    /// Write only when the row's unsigned difficulty byte does not exceed the
    /// active unsigned difficulty byte.
    pub fn set_state(&mut self, key: u32, state: u16, active_difficulty: u8) -> SetOutcome {
        match self.search(key) {
            Ok(at) => {
                let record = &mut self.records[at];
                if record.row.difficulty_raw > active_difficulty {
                    SetOutcome::DifficultyGated
                } else {
                    record.state = state;
                    SetOutcome::Written
                }
            }
            Err(_) => {
                self.note(Diagnostic::MissingKey(key));
                SetOutcome::Missing
            }
        }
    }

    pub fn reset_all(&mut self) {
        for record in &mut self.records {
            record.state = 0;
        }
    }

    /// The objective-state command handler. Its native dispatcher is not yet
    /// located; callers must supply an actual decoded command, not a guess.
    pub fn apply(&mut self, command: Command, active_difficulty: u8) -> CommandOutcome {
        let none = CommandOutcome {
            set: None,
            notice: None,
        };
        match command {
            Command::ResetAll => {
                self.reset_all();
                none
            }
            Command::Unknown(_) => none,
            Command::SetState(key, state) => {
                let set = self.set_state(key, state, active_difficulty);
                let notice = if set != SetOutcome::Written {
                    None
                } else {
                    match state {
                        1 => self.find(key).map(|record| {
                            if record.row.flag_raw != 0 {
                                record.row.title_text_raw
                            } else {
                                ACTIVATED_NOTICE_TOKEN
                            }
                        }),
                        2 => Some(COMPLETED_NOTICE_TOKEN),
                        3 => Some(FAILED_NOTICE_TOKEN),
                        _ => None,
                    }
                };
                CommandOutcome {
                    set: Some(set),
                    notice,
                }
            }
        }
    }

    /// Native subtype-A3 trigger poll: runtime header bit0 skips the query and
    /// returns raw status 3; otherwise the typed objective token is queried and
    /// state 1 returns raw status 2, anything else 3. Status meanings belong to
    /// the trigger scheduler and are not interpreted here.
    pub fn poll_a3(&mut self, header_bit0: bool, token_raw: u32) -> u32 {
        if header_bit0 {
            return 3;
        }
        if self.state(typed_token(token_raw, OBJECTIVE_PREFIX)) == 1 {
            2
        } else {
            3
        }
    }
}
