use super::*;
use std::{fs, os::unix::fs::symlink};

fn facts(home: &Path) -> Facts {
    let mut f = Facts::default();
    f.layout.home = home.into();
    f.layout.orch = home.join(".orch");
    f.integration.keys = Some((home.join("config"), String::new()));
    f
}

#[test]
fn disabled_and_edited() {
    let mut settings = Settings::parse("file".into(), "herdr.settings_popup=false").unwrap();
    let original = "[ui]\r\n";
    let all = updated(original, &settings, None).unwrap();
    assert_eq!(updated(&all, &settings, None).unwrap(), all);
    bindings(&all);
    assert_eq!(
        all.contains("combinaut.remote.open"),
        cfg!(feature = "remote")
    );
    let edit = all.replace("prefix+shift+s", "prefix+y");
    let fixed = updated(&edit, &settings, None).unwrap();
    assert!(!fixed.contains("prefix+y"));
    assert_eq!(fixed.matches("prefix+shift+s").count(), 1);
    for id in ["usage", "todo"] {
        settings.disabled.insert(id);
        let reduced = updated(&all, &settings, None).unwrap();
        assert!(!reduced.contains(&format!("combinaut.{id}")));
        assert!(reduced.contains("combinaut.settings.open"));
        settings.disabled.remove(id);
        let restored = updated(&reduced, &settings, None).unwrap();
        assert_eq!(restored.matches(&format!("combinaut.{id}")).count(), 1);
    }
}

#[test]
fn unpaired() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("config");
    let settings = Settings::default();
    let all = updated("", &settings, None).unwrap();
    let markers = all
        .lines()
        .filter(|l| l.starts_with('#'))
        .collect::<Vec<_>>();
    for text in [
        markers[0].into(),
        markers[2].into(),
        format!("{}\n{}", markers[1], markers[0]),
    ] {
        fs::write(&path, &text).unwrap();
        assert!(
            planned(path.clone(), &settings)
                .unwrap_err()
                .to_string()
                .contains("unpaired")
        );
        assert_eq!(read(&path).unwrap(), text);
    }
}

#[test]
fn linked_config() {
    let tmp = tempfile::tempdir().unwrap();
    let f = facts(tmp.path());
    let link = tmp.path().join("linked");
    let config = tmp.path().join("config");
    fs::write(&config, "[ui]\n").unwrap();
    symlink(&config, &link).unwrap();
    let (target, _) = planned(link.clone(), &f.settings).unwrap().unwrap();
    let mut writer = Writer::new(&f, &[], "").unwrap();
    writer.publish_keys(&target, None, |_| {}).unwrap();
    assert!(link.is_symlink());
    assert!(read(&config).unwrap().contains("prefix+t"));
    fs::write(&config, read(&config).unwrap() + "[theme]\n").unwrap();
    writer
        .publish_keys(&target, None, |_| panic!("redundant reload"))
        .unwrap();
    assert!(planned(link, &f.settings).unwrap().is_none());
    assert!(read(&config).unwrap().ends_with("[theme]\n"));
}
#[test]
fn partial_failure() {
    for plugin in ["todo-plugin", "settings-plugin"] {
        let tmp = tempfile::tempdir().unwrap();
        let f = facts(tmp.path());
        let path = tmp.path().join("config");
        fs::write(&path, "[ui]\n").unwrap();
        let mut writer = Writer::new(&f, &[], "").unwrap();
        let mut reload = false;
        let error = writer.link_popup(
            Path::new(plugin),
            |_, _| Err(Error::Probe("failed link".into())),
            |_| reload = true,
        );
        assert!(error.unwrap_err().to_string().contains("failed link"));
        let body = read(&path).unwrap();
        assert!(!body.contains("combinaut.settings"));
        assert_eq!(body.contains("combinaut.todo"), plugin == "settings-plugin");
        assert_eq!(reload, plugin == "settings-plugin");
    }
}
#[test]
fn concurrent_edits() {
    for churn in [true, false] {
        check_edits(churn);
    }
}
fn check_edits(churn: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let f = facts(tmp.path());
    let path = tmp.path().join("config");
    fs::write(&path, "[ui]\n").unwrap();
    let mut writer = Writer::new(&f, &[], "").unwrap();
    let mut count = 0;
    let result = writer.retry_keys(&path, None, || {
        if count == 0 || churn {
            fs::write(&path, read(&path)? + "# edit\n")?;
        }
        count += 1;
        Ok(())
    });
    assert_eq!(result.is_err(), churn);
    assert_eq!(count, if churn { 3 } else { 2 });
    let text = read(&path).unwrap();
    assert_eq!(text.matches("# edit").count(), if churn { 3 } else { 1 });
    assert_eq!(text.contains("prefix+t"), !churn);
    assert!(writer.notice.unwrap().contains("changed while"));
}
#[test]
fn temp_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("config");
    fs::write(&path, "[ui]").unwrap();
    assert!(
        Writer::stage(&path, b"replacement", |_| Err(
            std::io::ErrorKind::PermissionDenied.into()
        ))
        .is_err()
    );
    assert_eq!(read(&path).unwrap(), "[ui]");
}

fn bindings(all: &str) {
    for (id, key) in [
        ("todo", "prefix+t"),
        ("settings", "prefix+shift+s"),
        ("usage", "prefix+shift+u"),
    ] {
        assert_eq!(
            all.matches(&format!("command = \"combinaut.{id}.open\""))
                .count(),
            1
        );
        assert_eq!(all.matches(key).count(), 1);
    }
    assert!(!all.contains("combinaut.update"));
    assert!(!all.replace("\r\n", "").contains('\n'));
}

#[test]
fn popup_keys_leave_herdr_defaults_free() {
    // Herdr v0.9.5, src/config/model.rs, KeysConfig::default.
    let defaults = "? s shift+n shift+g shift+w shift+d w g q shift+r o c shift+t p n \
        1 2 3 4 5 6 7 8 9 shift+x shift+p e [ h j k l shift+h shift+j shift+k shift+l \
        tab shift+tab v minus x z r b";
    let mut taken = defaults
        .split_whitespace()
        .collect::<std::collections::BTreeSet<_>>();
    for (id, _, key, _) in KEYS {
        assert!(
            taken.insert(key.strip_prefix("prefix+").unwrap()),
            "{id}: {key}"
        );
    }
}

#[cfg(feature = "remote")]
#[test]
fn remote_popup_setting_and_override() {
    let mut settings = Settings::parse("file".into(), "herdr.remote_popup=false").unwrap();
    let all = updated("", &Settings::default(), None).unwrap();
    let off = updated(&all, &settings, None).unwrap();
    assert!(!off.contains("combinaut.remote.open"));
    settings
        .overrides(|k| (k == "ORCH_HERDR_REMOTE_POPUP").then(|| "1".into()))
        .unwrap();
    assert_eq!(updated(&off, &settings, None).unwrap(), all);
}
