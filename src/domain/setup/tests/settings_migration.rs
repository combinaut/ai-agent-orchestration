use super::*;

#[test]
fn migration_uses_free_backup_and_splits_repos() {
    let mut f = fixture();
    let old = f.layout.claude().join("orchestration.env");
    f.settings
        .migrate(
            &f.layout.home,
            &old,
            "ORCH_PR_AUTHOR=\"me\"\nORCH_BIG_REPO_REMOTES=acme/web",
        )
        .unwrap();
    f.entries
        .insert(old.with_extension("env.bak"), Entry::File(String::new()));
    let actions = plan(&f);
    assert!(
        actions.contains(&Action::Write(
            f.layout
                .claude()
                .join("orchestration-repo-snippets/acme/web.toml")
        ))
    );
    assert!(actions.contains(&Action::Move(old.clone(), old.with_extension("env.bak.1"))));
    assert!(f.settings.families.author);
}

#[test]
fn personal_config_is_seeded_and_retired_keys_dropped() {
    let parse = |text| Settings::parse("test.toml".into(), text);
    assert!(parse("guard.big_repo=true").is_err());
    assert!(parse("install.env='invalid'").is_err());
    assert!(
        parse("statusline.blocks=[]\ninstall.radar_path='old'")
            .unwrap()
            .needs_write
    );
    assert!(parse("watchers.service='true'").is_err());
    assert!(
        parse("statusline.blocks=[]\npr_tabs.topics=[]")
            .unwrap()
            .needs_write
    );
    assert!(!parse("statusline.blocks=[]").unwrap().needs_write);
    assert!(parse("").unwrap().needs_write);
}

#[test]
fn migration_validates_all_names_before_applying_settings() {
    let old = Path::new("orchestration.env");
    let mut settings = Settings::default();
    for name in [
        "owner",
        "/repo",
        "owner/",
        "owner/a/b",
        "../repo",
        "owner/.",
        "owner/..",
    ] {
        let text = format!("ORCH_PR_AUTHOR=me\nORCH_BIG_REPO_REMOTES='good/repo {name}'");
        assert!(settings.migrate(Path::new("/home/me"), old, &text).is_err());
        assert!(!settings.families.author);
        assert!(settings.migration.is_none());
    }
}

#[test]
fn migration_keeps_repo_order_and_last_setting() {
    let mut f = fixture();
    let old = f.layout.claude().join("orchestration.env");
    f.settings
        .migrate(
            &f.layout.home,
            &old,
            "# repos\nexport ORCH_BIG_REPO_REMOTES='a/b c/d'\nORCH_ENV=herdr\nORCH_ENV=none",
        )
        .unwrap();
    assert!(!f.settings.herdr);
    let mut actions = vec![];
    f.settings.plan(&f, &mut actions);
    let dir = f.layout.claude().join("orchestration-repo-snippets");
    assert_eq!(
        actions[1..3],
        [
            Action::Write(dir.join("a/b.toml")),
            Action::Write(dir.join("c/d.toml"))
        ]
    );
}

#[test]
fn migration_expands_home_and_respects_quoted_comments() {
    let mut f = fixture();
    let old = f.layout.claude().join("orchestration.env");
    for prefix in ["$HOME", "${HOME}"] {
        let text = format!(
            r#"ORCH_REPO_PATH="{prefix}/code/kit"
ORCH_ENV="none" # no herdr
ORCH_PR_AUTHOR="me" # my login
ORCH_WATCHERS_SERVICE="1" # on"#
        );
        f.settings.migrate(&f.layout.home, &old, &text).unwrap();
        assert_eq!(f.settings.repo.as_deref(), Some("/home/me/code/kit"));
        assert!(!f.settings.herdr);
        assert!(f.settings.services && f.settings.families.author);
    }
    assert!(
        f.settings
            .migrate(&f.layout.home, &old, "ORCH_REPO_PATH=$(pwd)")
            .is_err()
    );
    f.settings
        .migrate(&f.layout.home, &old, "ORCH_REPO_PATH='/a # b' # comment")
        .unwrap();
    assert_eq!(f.settings.repo.as_deref(), Some("/a # b"));
}

#[test]
fn known_global_sections_only() {
    let parse = |text| Settings::parse("config".into(), text);
    assert!(
        parse(include_str!(
            "../../../../config/orchestration.toml.example"
        ))
        .is_ok()
    );
    assert!(parse("[mystery]\nx=1").is_err());
}
