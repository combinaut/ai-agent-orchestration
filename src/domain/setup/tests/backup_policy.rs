fn assert_protected(actions: &[Action], path: &Path) {
    assert!(
        actions
            .windows(2)
            .any(|pair| pair == [Action::Backup(path.into()), Action::Write(path.into())])
    );
}

#[test]
fn installer_rewrites_without_backing_up_selected_targets() {
    let mut f = fixture();
    f.integration.herdr = Herdr::Install;
    f.integration.font = Some("/font".into());
    let old = f.layout.claude().join("orchestration.env");
    f.settings
        .migrate(&f.layout.home, &old, "ORCH_BIG_REPO_REMOTES=acme/web")
        .unwrap();
    let paths = [
        f.layout.claude().join(".orch-links"),
        f.settings.path.clone(),
        f.layout
            .claude()
            .join("orchestration-repo-snippets/acme/web.toml"),
        f.layout.home.join(".local/bin/herdr"),
        "/font".into(),
    ];
    for path in &paths {
        f.entries
            .insert(path.clone(), Entry::File("personal".into()));
    }
    let actions = plan(&f);
    for path in &paths {
        assert!(actions.contains(&Action::Write(path.clone())));
        assert!(!actions.contains(&Action::Backup(path.clone())));
    }
}
