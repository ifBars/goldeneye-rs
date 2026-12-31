use anyhow::{Context, Result, ensure};
use serde::Deserialize;

#[derive(Deserialize)]
struct Workspace {
    workspace_members: Vec<String>,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
}

fn select<'a>(args: &'a [String], workspace: &Workspace) -> Result<&'a str> {
    let [flag, name] = args else {
        anyhow::bail!("usage: cargo xtask check-fast -p <package>");
    };
    ensure!(flag == "-p", "expected -p <package>");
    ensure!(
        workspace
            .packages
            .iter()
            .any(|p| p.name == *name && workspace.workspace_members.contains(&p.id)),
        "unknown workspace package: {name}"
    );
    Ok(name)
}

pub fn run(args: Vec<String>) -> Result<()> {
    let data = super::output(
        "cargo".as_ref(),
        &["metadata", "--locked", "--no-deps", "--format-version", "1"],
    )?;
    let workspace = serde_json::from_slice(&data).context("reading workspace metadata")?;
    let name = select(&args, &workspace)?;
    println!("Scoped validation only (no receipt)");
    super::cargo(&[
        "clippy",
        "--locked",
        "-p",
        name,
        "--all-targets",
        "--no-deps",
        "--",
        "-D",
        "warnings",
    ])?;
    super::cargo(&["test", "--locked", "-p", name])
}

#[cfg(test)]
mod tests;
