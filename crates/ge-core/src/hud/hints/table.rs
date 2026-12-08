use crate::mission::objectives::typed_token;

/// Body text tokens per row.
pub const HINT_BODY_TOKENS: usize = 20;
/// High halfword admitted for hint text tokens.
pub const TEXT_PREFIX: u16 = 0x4300;
/// High halfword admitted for hint button/icon tokens.
pub const ICON_PREFIX: u16 = 0x7c10;

/// Raw source row, as supplied by the host's checked asset reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HintRow {
    pub key: u32,
    pub title_text_raw: u32,
    pub body_text_raw: [u32; HINT_BODY_TOKENS],
    pub picture_raw: u32,
    pub icon_raw: u32,
    pub next_hint_raw: u32,
    pub flags_raw: u32,
}

impl HintRow {
    /// Flag bit 0: the non-blocking compact form.
    pub const fn compact(&self) -> bool {
        self.flags_raw & 1 != 0
    }

    /// Flag bit 1, forwarded to the button-highlight request.
    pub const fn highlight_flag(&self) -> bool {
        self.flags_raw & 2 != 0
    }

    /// The icon token survives only with its typed prefix and nonzero index.
    pub const fn icon(&self) -> u32 {
        typed_token(self.icon_raw, ICON_PREFIX)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HintDiagnostic {
    /// A later arrival with an existing key; the first row is retained.
    DuplicateKey(u32),
    ResourceMissing,
    SheetMissing,
}

/// What the host found when it attempted the hint segment of the catalog load.
#[derive(Debug, Clone, Copy)]
pub enum HintSource<'a> {
    ResourceMissing,
    SheetMissing,
    Rows(&'a [HintRow]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HintLoadOutcome {
    /// The table already held rows; the source is not reread.
    AlreadyLoaded,
    Loaded {
        inserted: usize,
        duplicates: usize,
    },
    /// Diagnostic only; the native loader still reports success.
    SheetMissing,
    /// Diagnostic and a failed native return.
    ResourceMissing,
}

#[derive(Debug, Default)]
pub struct HintTable {
    rows: Vec<HintRow>,
    diagnostics: Vec<HintDiagnostic>,
}

impl HintTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// Load once. A populated table is left untouched; there is no state to
    /// reset, unlike the objective registry.
    pub fn load(&mut self, source: HintSource<'_>) -> HintLoadOutcome {
        if !self.rows.is_empty() {
            return HintLoadOutcome::AlreadyLoaded;
        }
        match source {
            HintSource::ResourceMissing => {
                self.diagnostics.push(HintDiagnostic::ResourceMissing);
                HintLoadOutcome::ResourceMissing
            }
            HintSource::SheetMissing => {
                self.diagnostics.push(HintDiagnostic::SheetMissing);
                HintLoadOutcome::SheetMissing
            }
            HintSource::Rows(rows) => {
                let (mut inserted, mut duplicates) = (0, 0);
                for row in rows {
                    match self.position(row.key) {
                        Ok(_) => {
                            self.diagnostics.push(HintDiagnostic::DuplicateKey(row.key));
                            duplicates += 1;
                        }
                        Err(at) => {
                            self.rows.insert(at, *row);
                            inserted += 1;
                        }
                    }
                }
                HintLoadOutcome::Loaded {
                    inserted,
                    duplicates,
                }
            }
        }
    }

    /// The native signed-index binary search over unsigned keys.
    fn position(&self, key: u32) -> Result<usize, usize> {
        let (mut low, mut high) = (0_i64, self.rows.len() as i64 - 1);
        while low <= high {
            let mid = (low + high) / 2;
            let probe = self.rows[mid as usize].key;
            if key > probe {
                low = mid + 1;
            } else if key < probe {
                high = mid - 1;
            } else {
                return Ok(mid as usize);
            }
        }
        Err(low as usize)
    }

    /// Row index for a raw key. Indices are stable once loaded.
    pub fn find(&self, key: u32) -> Option<usize> {
        self.position(key).ok()
    }

    pub fn row(&self, index: usize) -> Option<&HintRow> {
        self.rows.get(index)
    }

    pub fn rows(&self) -> &[HintRow] {
        &self.rows
    }

    pub fn diagnostics(&self) -> &[HintDiagnostic] {
        &self.diagnostics
    }
}
