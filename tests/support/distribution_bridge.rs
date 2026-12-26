use super::{Home, fs};

#[test]
fn legacy_downloads_direct_callers_to_setup_without_touching_a_clone() {
    let home = Home::new();
    fs::write(
        home.0.path().join("install.sh"),
        include_str!("../../install.sh"),
    )
    .unwrap();
    for args in [
        r#"-c "$(cat install.sh)" _"#,
        "install.sh --print-repo-path",
        "install.sh --links-only",
        "install.sh --env herdr",
        "install.sh --stage=link",
    ] {
        let out = home.run(&format!("bash {args}"), "ok", false);
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("orch setup"));
        assert_eq!(out.stdout, b"");
    }
}
