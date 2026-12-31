use super::*;

#[test]
fn rejects_paths_that_could_escape_asset_root() {
    for name in ["", ".", "..", "../code", "a/b", "a\\b", "C:code", "a\0b"] {
        assert!(validate_component(name).is_err(), "{name:?}");
    }
    assert!(validate_component("textures.bin").is_ok());
}

#[test]
fn identifies_code_separately_from_assets() {
    for path in ["main.dol", "modules/foo.REL", "code.elf", "module.rso"] {
        assert!(is_executable(path));
    }
    assert!(!is_executable("textures.bin"));
}

#[test]
fn directory_ends_are_exclusive_and_nested() {
    assert!(validate_directory(2, 3, 5, Some(3), "leaf").is_ok());
    assert!(validate_directory(2, 5, 5, None, "root").is_ok());
    for end in [0, 2, 6, usize::MAX] {
        assert_eq!(
            validate_directory(2, end, 5, None, "bad")
                .unwrap_err()
                .to_string(),
            "invalid directory range for bad"
        );
    }
    assert_eq!(
        validate_directory(2, 5, 5, Some(4), "child")
            .unwrap_err()
            .to_string(),
        "directory escapes parent: child"
    );
}

#[test]
fn separators_are_invalid_at_every_position() {
    for separator in ['/', '\\', ':', '\0'] {
        for at in 0..=3 {
            let mut name = String::from("abc");
            name.insert(at, separator);
            assert!(validate_component(&name).is_err());
        }
    }
    assert!(validate_component("a..b").is_ok());
}
