//! Package selection from Cargo's enabled, host-filtered build tree.
use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;

/// Read `cargo tree --prefix none --format {p}`. Paths with spaces and Cargo's
/// repeated-node suffix do not belong to the name/version key. Metadata still
/// supplies source and license paths. Same-name/version sources are retained
/// conservatively rather than risking removal of a required notice.
pub fn parse_tree(tree: &str) -> Result<BTreeSet<String>> {
    let mut packages = BTreeSet::new();
    for line in tree.lines().filter(|line| !line.trim().is_empty()) {
        let mut fields = line.split_whitespace();
        let name = fields.next().context("Cargo tree package name")?;
        let version = fields.next().context("Cargo tree package version")?;
        ensure!(
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && version.starts_with('v')
                && version.as_bytes().get(1).is_some_and(u8::is_ascii_digit),
            "unexpected Cargo tree package line: {line}"
        );
        packages.insert(format!("{name} {version}"));
    }
    ensure!(!packages.is_empty(), "Cargo build dependency tree is empty");
    Ok(packages)
}

#[cfg(test)]
#[path = "notice_packages/tests.rs"]
mod tests;
