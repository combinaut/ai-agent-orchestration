use super::*;

#[test]
fn herdr_and_chrome_follow_machine_facts() {
    let mut f = fixture();
    f.integration.herdr = Herdr::Foreign("/bin/herdr".into(), "0.8.7".into());
    assert!(
        matches!(plan(&f).as_slice(),[Action::Refuse(s)] if s.contains("0.8.7") && s.contains("herdr update && orch setup"))
    );
    f.integration.herdr = Herdr::Install;
    f.integration.chrome = Some("/chrome".into());
    assert!(plan(&f).contains(&Action::Write(f.layout.home.join(".local/bin/herdr"))));
    assert!(plan(&f).contains(&Action::Write(
        "/chrome/NativeMessagingHosts/orch.pr_tabs.json".into()
    )));
    f.integration.font = Some("/font".into());
    f.entries.insert("/font".into(), link("/foreign"));
    assert!(refused(&f));
}

#[test]
fn edited_chrome_files_are_backed_up_before_writing() {
    let mut f = fixture();
    f.integration.chrome = Some("/chrome".into());
    let launcher = f.layout.orch.join("state/pr-tabs/pr-tabs-host");
    let manifest = PathBuf::from("/chrome/NativeMessagingHosts/orch.pr_tabs.json");
    f.entries
        .insert(launcher.clone(), Entry::File("echo mine".into()));
    f.entries
        .insert(manifest.clone(), Entry::File(r#"{"path":"/mine"}"#.into()));
    let actions = plan(&f);
    assert_protected(&actions, &launcher);
    assert_protected(&actions, &manifest);
}

#[test]
fn disabled_popup_unlinks_once() {
    let mut f = fixture();
    f.settings = Settings::parse(f.settings.path, "[herdr]\ntodo_popup=false").unwrap();
    let id = "combinaut.todo".to_owned();
    let path = f.layout.repo.join("env/herdr/todo-plugin");
    assert!(!plan(&f).contains(&Action::Plugin(path.clone())));
    assert!(!plan(&f).contains(&Action::UnlinkPlugin(id.clone())));
    f.integration
        .plugins
        .insert(id.clone(), format!("local:{}", path.display()));
    assert!(plan(&f).contains(&Action::UnlinkPlugin(id)));
    assert!(!plan(&f).contains(&Action::Plugin(path)));
}

#[test]
fn sidebar_and_radar_require_their_machine_facts() {
    let mut f = fixture();
    let agents = f.layout.repo.join("env/herdr/agents-plugin");
    assert!(!plan(&f).contains(&Action::Plugin(agents.clone())));
    f.integration.sidebar = Sidebar::Ready;
    assert!(plan(&f).contains(&Action::Plugin(agents.clone())));
    assert!(!plan(&f).contains(&Action::RetireRadar));
    f.integration.plugins.insert(
        "combinaut.agents".into(),
        format!("local:{}", agents.display()),
    );
    f.integration.sidebar = Sidebar::ManagedRadar;
    assert!(!plan(&f).contains(&Action::Plugin(agents)));
    assert!(plan(&f).contains(&Action::RetireRadar));
}

#[test]
fn independent_popups() {
    let mut f = fixture();
    f.settings = Settings::parse("test".into(), "herdr.settings_popup=false").unwrap();
    let path = |name: &str| PathBuf::from(format!("/kit/env/herdr/{name}-plugin"));
    let initial = plan(&f);
    for name in ["todo", "settings", "usage", "update"] {
        assert!(initial.contains(&Action::Plugin(path(name))));
        f.integration.plugins.insert(
            format!("combinaut.{name}"),
            format!("local:{}", path(name).display()),
        );
    }
    for name in ["todo", "usage", "update"] {
        f.settings = Settings::parse("test".into(), &format!("herdr.{name}_popup=false")).unwrap();
        let actions = plan(&f);
        assert!(actions.contains(&Action::UnlinkPlugin(format!("combinaut.{name}"))));
        assert_eq!(
            actions
                .iter()
                .filter(|a| matches!(a, Action::UnlinkPlugin(_)))
                .count(),
            1
        );
        assert!(!actions.contains(&Action::Plugin(path("settings"))));
    }
    f.settings = Settings::parse("test".into(), "herdr.todo_popup=true").unwrap();
    assert!(!plan(&f).contains(&Action::Plugin(path("todo"))));
}

#[test]
fn move_plugin_relinks_without_unlink() {
    let mut f = fixture();
    f.integration.plugins.insert(
        "combinaut.todo".into(),
        "local:/old/env/herdr/todo-plugin".into(),
    );
    let actions = plan(&f);
    assert!(actions.contains(&Action::Plugin(f.layout.repo.join("env/herdr/todo-plugin"))));
    assert!(!actions.contains(&Action::UnlinkPlugin("combinaut.todo".into())));
}

#[test]
fn remote_popup_follows_the_build() {
    let f = fixture();
    let path = f.layout.repo.join("env/herdr/remote-plugin");
    assert_eq!(
        plan(&f).contains(&Action::Plugin(path)),
        cfg!(feature = "remote")
    );
}
