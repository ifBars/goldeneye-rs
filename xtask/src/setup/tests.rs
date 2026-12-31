use super::*;

fn available(name: &str) -> Option<String> {
    match name {
        "node" | "bun" | "cargo-llvm-cov" => None,
        _ => Some(format!("{name} 1.2.3")),
    }
}

#[test]
fn optional_absence_and_windows_tools_are_distinct() {
    let checks = inspect(true, 4, Some("3".into()), "1.2.3", available);
    assert!(checks.iter().all(|c| c.required == c.ok));
    for name in ["cl", "cmake"] {
        assert!(checks.iter().any(|c| c.name == name && c.required));
    }
}

#[test]
fn wrong_versions_missing_compiler_and_job_limits_fail() {
    for jobs in [None, Some("0"), Some("2"), Some("invalid")] {
        let checks = inspect(false, 1, jobs.map(String::from), "1.2.4", |name| {
            if name == "cc" { None } else { available(name) }
        });
        for name in ["rustc", "cargo", "cc", "CARGO_BUILD_JOBS"] {
            assert!(
                checks
                    .iter()
                    .any(|c| c.name == name && c.required && !c.ok && !c.fix.is_empty())
            );
        }
        assert!(!checks.iter().any(|c| c.name == "cl"));
    }
}
