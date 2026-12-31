use super::*;

#[test]
fn only_one_exact_workspace_member() {
    let workspace: Workspace = serde_json::from_str(
        r#"{
        "workspace_members":["a"],
        "packages":[{"id":"a","name":"app"},{"id":"b","name":"dep"}]
    }"#,
    )
    .unwrap();
    let check = |args: &[&str]| {
        let args = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        select(&args, &workspace).map(str::to_owned)
    };
    assert_eq!(check(&["-p", "app"]).unwrap(), "app");
    for args in [
        &[][..],
        &["-p"],
        &["-p", "app", "extra"],
        &["--", "app"],
        &["-p", "dep"],
        &["-p", "unknown"],
        &["-p", "*"],
    ] {
        assert!(check(args).is_err());
    }
}
