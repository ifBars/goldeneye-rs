//! The characters players can pick in a multiplayer match.
use super::{Definitions, PrimaryRow};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;

/// Pick groups of the multiplayer characters, in the original's order. No flag
/// marks a multiplayer character; the original takes every row of these.
pub const GROUPS: [u32; 13] = [
    0x4d00_0041,
    0x4d00_0042,
    0x4d00_0043,
    0x4d00_0044,
    0x4d00_0045,
    0x4d00_0031,
    0x4d00_0035,
    0x4d00_0030,
    0x4d00_0032,
    0x4d00_0034,
    0x4d00_0033,
    0x4d00_002f,
    0x4d00_0040,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterSkin {
    pub skin: u32,
    /// Replaces the skin's own texture. That each one belongs to the skin in
    /// the same place is inferred.
    pub texture: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayableCharacter {
    pub key: u32,
    pub group: u32,
    /// Text token.
    pub name: u32,
    /// Resource holding the third-person clips.
    pub clip_file: u32,
    /// Resource holding the skins.
    pub file: u32,
    /// Resource holding the first-person arms.
    pub arms_file: u32,
    /// Drawn together; never empty.
    pub skins: Vec<CharacterSkin>,
}

/// Every character of [`GROUPS`], group by group and in source order within
/// one. A key that repeats keeps its first row.
pub fn playable(definitions: &Definitions<'_>) -> Result<Vec<PlayableCharacter>> {
    let mut arms = BTreeMap::new();
    for index in 0..definitions.secondary_count().unwrap_or(0) {
        let row = definitions.secondary(index)?;
        arms.entry(row.key()).or_insert(row.words()[1]);
    }
    let mut found: Vec<(usize, PlayableCharacter)> = Vec::new();
    for index in 0..definitions.primary_count().unwrap_or(0) {
        let row = definitions.primary(index)?;
        let Some(place) = GROUPS.iter().position(|&group| group == row.group_word()) else {
            continue;
        };
        if found.iter().all(|(_, other)| other.key != row.key()) {
            found.push((place, character(&row, arms.get(&row.key()).copied())?));
        }
    }
    found.sort_by_key(|&(place, _)| place);
    Ok(found.into_iter().map(|(_, character)| character).collect())
}

fn character(row: &PrimaryRow, arms: Option<u32>) -> Result<PlayableCharacter> {
    let words = row.words();
    let present = |word: u32| (word != u32::MAX && word != 0).then_some(word);
    let skins: Vec<_> = (0..3)
        .filter_map(|place| {
            Some(CharacterSkin {
                skin: present(words[7 + place])?,
                texture: present(words[10 + place]),
            })
        })
        .collect();
    ensure!(
        words[6] >> 24 == 0x01
            && present(words[7]).is_some()
            && skins.iter().all(|part| part.skin >> 24 == 0x0d),
        "character {:#010x} does not name its file and skins",
        row.key()
    );
    let arms_file = arms
        .filter(|file| file >> 24 == 0x01)
        .with_context(|| format!("character {:#010x} has no arms", row.key()))?;
    Ok(PlayableCharacter {
        arms_file,
        key: row.key(),
        group: row.group_word(),
        name: words[2],
        clip_file: words[3],
        file: words[6],
        skins,
    })
}

#[cfg(test)]
#[path = "tests/playable.rs"]
mod tests;
