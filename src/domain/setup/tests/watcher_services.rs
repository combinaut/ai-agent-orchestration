use super::*;

fn service_fixture() -> Facts {
    let mut f = fixture();
    f.settings.services = Some(true);
    f.settings.families.usage = false;
    f.inventory.sources = [
        "linux/context",
        "macos/context",
        "linux/coord-audit",
        "linux/coord-pulls",
        "linux/coord-usage",
    ]
    .into_iter()
    .map(|suffix| {
        (
            Destination::Claude,
            format!("coordinator/watchers/service/{suffix}.service.template").into(),
        )
    })
    .collect();
    f.inventory.sources.push((
        Destination::Claude,
        "coordinator/service/linux/map.timer.template".into(),
    ));
    f.units.services.insert("old".into(), true);
    f
}

#[test]
fn registrations_follow_platform_and_families() {
    let mut f = service_fixture();
    let mut actions = vec![];
    services::sync(&f, &mut actions);
    assert!(matches!(
        actions.as_slice(),
        [
            Action::Stop(_),
            Action::Remove(_),
            Action::Write(_),
            Action::Register(_),
            Action::Write(_)
        ]
    ));
    f.settings.families.author = true;
    f.settings.families.usage = true;
    f.settings.families.legacy = true;
    assert_eq!(
        plan(&f)
            .iter()
            .filter(|a| matches!(a, Action::Register(_)))
            .count(),
        5
    );
}

#[test]
fn pending_migration_or_disabled_services_skip_registration() {
    let mut f = service_fixture();
    f.units.migration_pending = true;
    assert!(
        !plan(&f)
            .iter()
            .any(|a| matches!(a, Action::Register(_) | Action::Stop(_)))
    );
    f.units.migration_pending = false;
    f.settings.services = Some(false);
    assert!(!plan(&f).iter().any(|a| matches!(a, Action::Register(_))));
}

#[test]
fn service_restarts_only_on_revision_change() {
    let mut f = fixture();
    let path = PathBuf::from("coordinator/watchers/service/linux/context.service");
    let rendered = f.layout.claude().join(&path);
    f.inventory
        .sources
        .push((Destination::Claude, path.with_extension("service.template")));
    f.settings.services = Some(true);
    f.settings.needs_write = false;
    f.units.services.insert("context.service".into(), true);
    f.entries
        .insert(rendered.clone(), Entry::File("unit".into()));
    f.entries.insert(
        f.layout
            .claude()
            .join("coordinator/watchers/.registered-revision"),
        Entry::File("abc 123\n".into()),
    );
    assert!(plan(&f).contains(&Action::Restart(rendered.clone())));
    f.units.revision = "abc 123".into();
    assert!(!plan(&f).contains(&Action::Restart(rendered.clone())));
    f.units
        .templates
        .insert(rendered.clone(), "unit @ORCH_CONFIG@".into());
    assert!(plan(&f).contains(&Action::Write(rendered.clone())));
    f.entries.insert(
        rendered.clone(),
        Entry::File(format!("unit {}", f.settings.path.display())),
    );
    assert!(!plan(&f).contains(&Action::Write(rendered.clone())));
    f.units.services.insert("context.service".into(), false);
    assert!(plan(&f).contains(&Action::Register(rendered)));
}

#[test]
fn only_rendered_service_gets_a_backup() {
    let mut f = fixture();
    f.layout.system = System::Mac;
    f.settings.services = Some(true);
    f.units.service_dir = f.layout.home.join("Library/LaunchAgents");
    let path = PathBuf::from("coordinator/watchers/service/macos/context.plist");
    let rendered = f.layout.claude().join(&path);
    let installed = f.units.service_dir.join("context.plist");
    let marker = f
        .layout
        .claude()
        .join("coordinator/watchers/.registered-revision");
    f.inventory
        .sources
        .push((Destination::Claude, path.with_extension("plist.template")));
    f.units.templates.insert(rendered.clone(), "current".into());
    for path in [&rendered, &installed, &marker] {
        f.entries.insert(path.clone(), Entry::File("old".into()));
    }
    let actions = plan(&f);
    assert_protected(&actions, &rendered);
    for path in [installed, marker] {
        assert!(actions.contains(&Action::Write(path.clone())));
        assert!(!actions.contains(&Action::Backup(path)));
    }
}

#[test]
fn disabled_services_retire_both_generations_and_revision() {
    let mut f = service_fixture();
    f.settings.services = Some(false);
    f.switching = true;
    let marker = f
        .layout
        .claude()
        .join("coordinator/watchers/.registered-revision");
    f.entries
        .insert(marker.clone(), Entry::File("current".into()));
    f.units.services.clear();
    let mut expected = vec![];
    for name in [
        "com.combinaut.coord-legacy-map.timer",
        "com.combinaut.coord-watcher-hog.service",
        "orch.coord-watcher-gone.service",
    ] {
        f.units.services.insert(name.into(), true);
        expected.extend([Action::Stop(name.into()), Action::Remove(name.into())]);
    }
    expected.push(Action::Remove(marker));
    let mut actual = vec![];
    services::sync(&f, &mut actual);
    assert_eq!(actual, expected);
}

#[test]
fn upgrade_stops_old_generation_before_registration() {
    let mut f = service_fixture();
    f.settings.families.legacy = true;
    let old = PathBuf::from("com.combinaut.coord-legacy-map.timer");
    f.units.services.insert(old.clone(), true);
    let mut actions = vec![];
    services::sync(&f, &mut actions);
    assert_eq!(
        &actions[..4],
        &[
            Action::Stop(old.clone()),
            Action::Remove(old),
            Action::Stop("old".into()),
            Action::Remove("old".into())
        ]
    );
    let registered: Vec<_> = actions
        .iter()
        .filter_map(|a| match a {
            Action::Register(p) => p.file_name().unwrap().to_str(),
            _ => None,
        })
        .collect();
    assert_eq!(registered, ["context.service", "map.timer"]);
}

#[test]
fn explicit_watcher_opt_out_overrides_the_default() {
    for (config, enabled) in [("", true), ("watchers.service = false", false)] {
        let settings = Settings::parse("settings.toml".into(), config).unwrap();
        assert_eq!(settings.services_enabled(), enabled);
    }
}
