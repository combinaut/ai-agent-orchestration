use super::*;
#[test]
fn every_global_setting_has_one_row_and_help() {
    let rows = catalog::rows();
    for s in crate::domain::settings::settings().filter(|s| s.global()) {
        assert_eq!(
            rows.iter().filter(|r| r.setting.key == s.key).count(),
            1,
            "{}",
            s.key
        );
        assert_ne!(help::help(s.key), ("", ""));
    }
}

#[test]
fn tab_screens() {
    let (mut app, _home) = setup(Tab::StatusLine);
    app.store.path = "~/.claude/orchestration.toml".into();
    for (tab, title) in TABS {
        app.visit(tab);
        insta::assert_snapshot!(title.replace(' ', "_"), picture(&mut app, 100, 26));
    }
}
