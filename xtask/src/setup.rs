use anyhow::{Result, ensure};
use serde::Serialize;
use std::{env, process::Command, thread};

#[derive(Serialize)]
struct Check {
    name: &'static str,
    required: bool,
    ok: bool,
    observed: String,
    fix: String,
}

fn probe(tool: &str) -> Option<String> {
    let program = match tool {
        "cmake" => env::var_os("CMAKE").unwrap_or_else(|| tool.into()),
        _ => tool.into(),
    };
    let arg = if tool == "cl" { "/?" } else { "--version" };
    let result = Command::new(program)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env("CARGO_NET_OFFLINE", "true")
        .arg(arg)
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    let bytes = if result.stdout.is_empty() {
        &result.stderr
    } else {
        &result.stdout
    };
    String::from_utf8_lossy(bytes)
        .lines()
        .next()
        .map(str::to_owned)
}

fn inspect(
    windows: bool,
    cpus: usize,
    jobs: Option<String>,
    version: &str,
    mut read: impl FnMut(&str) -> Option<String>,
) -> Vec<Check> {
    let mut checks = Vec::new();
    let mut tool = |name: &'static str, required, fix: &str| {
        let value = read(name);
        let ok = value.as_deref().is_some_and(|line| match name {
            "rustc" | "cargo" => line.split_whitespace().nth(1) == Some(version),
            "node" => line.starts_with("v24."),
            _ => !line.trim().is_empty(),
        });
        checks.push(Check {
            name,
            required,
            ok,
            observed: value.unwrap_or_else(|| "unavailable".into()),
            fix: fix.into(),
        });
    };
    for name in ["rustc", "cargo"] {
        tool(
            name,
            true,
            &format!("Use the pinned Rust {version} toolchain"),
        );
    }
    tool(
        "rustfmt",
        true,
        "Add the rustfmt component to the pinned toolchain",
    );
    tool(
        "clippy-driver",
        true,
        "Add the clippy component to the pinned toolchain",
    );
    if windows {
        tool(
            "cl",
            true,
            "Open a Visual Studio Developer shell with MSVC C++ tools",
        );
        tool("cmake", true, "Set CMAKE or add CMake to PATH for SDL3");
    } else {
        tool(
            "cc",
            true,
            "Put a native C compiler on PATH for native dependencies",
        );
    }
    tool(
        "cargo-llvm-cov",
        false,
        "Install cargo-llvm-cov for coverage",
    );
    tool("bun", false, "Install Bun for dashboard packages");
    tool("node", false, "Use Node 24 for dashboard tests");
    let limit = (cpus * 3 / 4).max(1);
    checks.push(Check {
        name: "CARGO_BUILD_JOBS",
        required: true,
        ok: jobs
            .as_deref()
            .and_then(|v| v.parse::<usize>().ok())
            .is_some_and(|n| (1..=limit).contains(&n)),
        observed: jobs.unwrap_or_else(|| "unset".into()),
        fix: format!("Set CARGO_BUILD_JOBS to 1 through {limit} and run Cargo tasks serially"),
    });
    checks
}

pub fn run(args: Vec<String>) -> Result<()> {
    ensure!(
        args.is_empty() || args == ["--json"],
        "usage: cargo xtask doctor [--json]"
    );
    let version = include_str!("../../rust-toolchain.toml")
        .lines()
        .find_map(|line| line.strip_prefix("channel = "))
        .expect("toolchain channel")
        .trim_matches('"');
    let checks = inspect(
        cfg!(windows),
        thread::available_parallelism().map_or(1, usize::from),
        env::var("CARGO_BUILD_JOBS").ok(),
        version,
        probe,
    );
    let passed = checks.iter().all(|c| !c.required || c.ok);
    if args.is_empty() {
        for c in &checks {
            let level = if c.required { "required" } else { "optional" };
            let status = if c.ok { "ok" } else { "failed" };
            println!("[{level}] {} {status} ({})", c.name, c.observed);
            if !c.ok {
                println!("  {}", c.fix);
            }
        }
    } else {
        println!(
            "{}",
            serde_json::json!({"passed": passed, "checks": checks})
        );
    }
    ensure!(passed, "required setup checks failed");
    Ok(())
}

#[cfg(test)]
mod tests;
