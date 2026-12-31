//! Which trigger kinds and script opcodes the campaign uses that the build has
//! no rule for. The disc supplies the rows and the build's own code supplies
//! what it handles, so the report shrinks as rules are added. A handled kind
//! has a rule; it does not mean the running game performs its effects.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use anyhow::{Context, Result, ensure};
use ge_assets::{
    mission::{
        self, LevelCatalog, TriggerBudget, trigger_scripts,
        trigger_usage::{RowUsage, Script},
    },
    resource::GameAssets,
    supplied_data::LoadBudget,
    trigger_classes::{self, View},
};
use ge_core::mission::{trigger_scripts::decoded, triggers::Descriptor};

const INDEX: &str = "Filelist.bin";
/// First map of a resource, by directory index.
const FIRST_MAP: u32 = 0x8500_0000;
/// Longest chain of linked maps followed from a level.
const CHAIN: usize = 8;
const SCRIPT_BUDGET: trigger_scripts::Budget = trigger_scripts::Budget {
    maps: 16,
    rows: 65_536,
    types: 4_096,
    scripts: 4_096,
};

/// A trigger kind, labelled by its subtype byte when the supplied class table
/// has one there and by its native index otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Subtype(u8),
    Native(u32),
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Subtype(subtype) => write!(f, "{subtype:02x}"),
            Self::Native(index) => write!(f, "native {index}"),
        }
    }
}

/// What one level uses. Only gaps are kept by name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Level {
    name: String,
    rows: usize,
    scripts: usize,
    unreadable: usize,
    /// Rows of each kind without a rule.
    kinds: BTreeMap<Kind, usize>,
    /// The undecoded opcodes of each script that has any.
    blocked: Vec<BTreeSet<u8>>,
}

impl Level {
    /// `gap` names the kind of a row the build has no rule for.
    fn add(&mut self, row: &RowUsage, gap: Option<Kind>) {
        self.rows += 1;
        if let Some(kind) = gap {
            *self.kinds.entry(kind).or_default() += 1;
        }
        match &row.script {
            Script::Absent => {}
            Script::Unreadable => self.unreadable += 1,
            Script::Program(program) => {
                self.scripts += 1;
                let missing: BTreeSet<u8> = program
                    .instructions
                    .iter()
                    .map(|instruction| instruction.op)
                    .filter(|op| !decoded(*op))
                    .collect();
                if !missing.is_empty() {
                    self.blocked.push(missing);
                }
            }
        }
    }
}

/// One missing kind or opcode over all levels.
#[derive(Debug, PartialEq, Eq)]
struct Gap<K> {
    key: K,
    /// Rows for a kind, scripts for an opcode.
    uses: usize,
    /// Scripts this opcode alone holds up. Zero for kinds.
    alone: usize,
    levels: usize,
    first: usize,
}

fn gaps<K: Ord + Copy>(
    per_level: impl Iterator<Item = BTreeMap<K, (usize, usize)>>,
) -> Vec<Gap<K>> {
    let mut all: BTreeMap<K, Gap<K>> = BTreeMap::new();
    for (index, level) in per_level.enumerate() {
        for (key, (uses, alone)) in level {
            let gap = all.entry(key).or_insert(Gap {
                key,
                uses: 0,
                alone: 0,
                levels: 0,
                first: index,
            });
            gap.uses += uses;
            gap.alone += alone;
            gap.levels += 1;
        }
    }
    let mut gaps: Vec<_> = all.into_values().collect();
    // The earliest level first, then whatever unblocks the most.
    gaps.sort_by_key(|gap| {
        (
            gap.first,
            std::cmp::Reverse((gap.levels, gap.uses)),
            gap.key,
        )
    });
    gaps
}

fn kind_gaps(levels: &[Level]) -> Vec<Gap<Kind>> {
    gaps(levels.iter().map(|level| {
        level
            .kinds
            .iter()
            .map(|(kind, rows)| (*kind, (*rows, 0)))
            .collect()
    }))
}

fn opcode_gaps(levels: &[Level]) -> Vec<Gap<u8>> {
    gaps(levels.iter().map(|level| {
        let mut ops: BTreeMap<u8, (usize, usize)> = BTreeMap::new();
        for script in &level.blocked {
            for op in script {
                let entry = ops.entry(*op).or_default();
                entry.0 += 1;
                entry.1 += usize::from(script.len() == 1);
            }
        }
        ops
    }))
}

fn render(levels: &[Level]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let (kinds, ops) = (kind_gaps(levels), opcode_gaps(levels));
    let name = |index: usize| levels[index].name.as_str();
    let _ = writeln!(out, "Trigger kinds without a rule: {}", kinds.len());
    let _ = writeln!(
        out,
        "  {:<10} {:>6} {:>7}  first in",
        "kind", "rows", "levels"
    );
    for gap in &kinds {
        let _ = writeln!(
            out,
            "  {:<10} {:>6} {:>7}  {}",
            gap.key.to_string(),
            gap.uses,
            gap.levels,
            name(gap.first)
        );
    }
    let _ = writeln!(out, "\nScript opcodes without a rule: {}", ops.len());
    let _ = writeln!(
        out,
        "  {:<6} {:>7} {:>6} {:>7}  first in",
        "opcode", "scripts", "alone", "levels"
    );
    for gap in &ops {
        let _ = writeln!(
            out,
            "  {:<6} {:>7} {:>6} {:>7}  {}",
            format!("{:02x}", gap.key),
            gap.uses,
            gap.alone,
            gap.levels,
            name(gap.first)
        );
    }
    let _ = writeln!(out, "\nLevels, in play order");
    let _ = writeln!(
        out,
        "  {:<20} {:>6} {:>7} {:>7} {:>10}  new here",
        "level", "rows", "scripts", "blocked", "unreadable"
    );
    for (index, level) in levels.iter().enumerate() {
        let new: Vec<String> = kinds
            .iter()
            .filter(|gap| gap.first == index)
            .map(|gap| format!("kind {}", gap.key))
            .chain(
                ops.iter()
                    .filter(|gap| gap.first == index)
                    .map(|gap| format!("opcode {:02x}", gap.key)),
            )
            .collect();
        let _ = writeln!(
            out,
            "  {:<20} {:>6} {:>7} {:>7} {:>10}  {}",
            level.name,
            level.rows,
            level.scripts,
            level.blocked.len(),
            level.unreadable,
            new.join(", ")
        );
    }
    out
}

/// The kind of a row the build has no rule for, or `None` when it has one or
/// the original creates no object for it.
fn kind_gap(classes: &View<'_>, native_type_index: u32) -> Result<Option<Kind>> {
    if trigger_classes::supports(native_type_index) {
        let raw = classes.descriptor(native_type_index)?;
        let descriptor = Descriptor {
            native_type_index,
            class: raw.class,
            subtype: raw.subtype,
            enable_byte_raw: raw.enable_byte_raw as u8,
        };
        if descriptor.kind().is_some() || descriptor.is_source_null() {
            return Ok(None);
        }
    }
    Ok(Some(match classes.report_subtype(native_type_index)? {
        Some(subtype) => Kind::Subtype(subtype),
        None => Kind::Native(native_type_index),
    }))
}

/// File name of a resource without its directory or extension.
fn stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn survey(assets: &mut GameAssets, classes: &View<'_>, hash: u32) -> Result<Level> {
    let mut level = Level {
        name: assets
            .index
            .entries
            .iter()
            .find(|entry| entry.hash == hash)
            .map_or_else(|| format!("{hash:08x}"), |entry| stem(&entry.path).into()),
        ..Level::default()
    };
    let mut next = Some(hash);
    for _ in 0..CHAIN {
        let Some(file) = next else {
            return Ok(level);
        };
        let edb = assets.load_edb(&format!("{file:#010x}"))?;
        let rows = edb
            .mission_trigger_usage(FIRST_MAP, SCRIPT_BUDGET)?
            .with_context(|| format!("resource {file:#010x} has no map"))?;
        for row in &rows {
            level.add(row, kind_gap(classes, row.native_type_index)?);
        }
        next = edb
            .mission_linked_map(
                FIRST_MAP,
                TriggerBudget {
                    maps: SCRIPT_BUDGET.maps,
                    rows: SCRIPT_BUDGET.rows,
                    types: SCRIPT_BUDGET.types,
                },
            )?
            .map(|link| link.file);
    }
    ensure!(
        next.is_none(),
        "level {hash:#010x} links more than {CHAIN} maps"
    );
    Ok(level)
}

pub fn run(disc: &Path) -> Result<()> {
    let mut assets = GameAssets::open(disc, INDEX)?;
    let data = assets.disc.supplied_data(LoadBudget {
        max_dol_bytes: 16 * 1024 * 1024,
        retained_data_bytes: 1024 * 1024,
    })?;
    let catalog = LevelCatalog::read(
        &assets.load_edb(&format!("{:#010x}", mission::CATALOG_RESOURCE))?,
        mission::Budget {
            primary: 1_024,
            secondary: 256,
        },
    )?;
    let mut levels = Vec::new();
    for row in catalog.secondary() {
        levels.push(survey(&mut assets, &data.trigger_classes(), row[0])?);
    }
    ensure!(!levels.is_empty(), "the campaign sheet has no levels");
    print!("{}", render(&levels));
    Ok(())
}

#[cfg(test)]
mod tests;
