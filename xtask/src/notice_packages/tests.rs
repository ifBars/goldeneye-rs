use super::*;

#[test]
fn retains_versions_and_ignores_duplicate_markers_and_path_spaces() {
    let packages = parse_tree(
        "goldeneye v0.1.0 (D:\\Game Sources\\goldeneye)\n\n\
         sdl3-sys v0.7.3+SDL-3.4.20\n\
         sdl3-sys v0.7.3+SDL-3.4.20 (*)\n\
         another v1.0.0\nanother v2.0.0\n",
    )
    .unwrap();
    assert_eq!(packages.len(), 4);
    assert!(packages.contains("sdl3-sys v0.7.3+SDL-3.4.20"));
    assert!(!packages.contains("sdl3-image-src v3.4.8"));
}

#[test]
fn unexpected_output_fails_instead_of_silently_omitting_notices() {
    for tree in [
        "",
        "\n",
        "package",
        "package 1.0.0",
        "package version",
        "[build-dependencies]",
    ] {
        assert!(parse_tree(tree).is_err(), "{tree:?}");
    }
}
