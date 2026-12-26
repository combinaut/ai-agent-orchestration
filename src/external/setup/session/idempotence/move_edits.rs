use super::{Error, Event, Session, env, fs, run_isolated};
use crate::domain::setup::Action;

fn save_blocks(path: &std::path::Path) {
    use crate::{
        domain::settings::{Store, settings},
        external::settings::popup::FileStore,
    };
    let (store, mut draft) = FileStore::open().unwrap();
    assert_eq!(store.path(), path);
    store.reload(&mut draft).unwrap();
    let blocks = settings().find(|s| s.key == "statusline.blocks").unwrap();
    draft.stage(blocks, "context").unwrap();
    store.save(&mut draft).unwrap();
}

#[test]
fn setup_preserves_popup_edit_at_settings_write() {
    let key = "ORCH_TEST_POPUP_EDIT";
    if env::var_os(key).is_none() {
        return run_isolated("setup_preserves_popup_edit_at_settings_write", key, "1");
    }
    let home = env::current_dir().unwrap().join("home");
    assert_eq!(env::var_os("HOME").unwrap(), home);
    fs::create_dir(&home).unwrap();
    let session = Session::open(false, Some("none".into())).unwrap();
    let path = &session.facts.settings.path;
    let mut saved = false;
    let result = session.apply(&session.config, |_, action, event| {
        if matches!(event, Event::Start) && matches!(action, Action::Write(p) if p == path) {
            save_blocks(path);
            saved = true;
        }
        Ok(())
    });
    assert!(saved);
    assert!(fs::read_to_string(path).unwrap().contains("[\"context\"]"));
    if let Err(error) = result {
        assert!(
            error.to_string().contains("changed during setup"),
            "{error}"
        );
        super::install(&Session::open(false, Some("none".into())).unwrap());
    }
    assert!(fs::read_to_string(path).unwrap().contains("[\"context\"]"));
}

#[test]
fn refuses_live_input_changes() {
    check("refuses_live_input_changes", false);
}

#[test]
fn cancellation_keeps_live_edits() {
    check("cancellation_keeps_live_edits", true);
}

fn check(test: &str, cancel: bool) {
    let key = "ORCH_TEST_EDIT";
    let Ok(name) = env::var(key) else {
        for name in ["CLAUDE.md", "settings.json", "missing"] {
            run_isolated(test, key, name);
        }
        return;
    };
    exercise(&name, cancel);
}
fn exercise(name: &str, cancel: bool) {
    let home = env::current_dir().unwrap().join("home");
    assert_eq!(env::var_os("HOME").unwrap(), home);
    let dir = home.join(".claude");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(if name == "missing" { "CLAUDE.md" } else { name });
    if name != "missing" {
        fs::write(&file, "{}").unwrap();
    }
    let session = Session::open(false, Some("none".into())).unwrap();
    let result = session.apply(&session.config, |_, action, event| {
        if !matches!(event, Event::Done) {
            return Ok(());
        }
        if cancel && matches!(action,Action::Write(p)|Action::Merge(p,_) if p==&file) {
            fs::write(&file, "edited").unwrap();
            return Err(Error::Io(std::io::ErrorKind::Interrupted.into()));
        }
        if !cancel && matches!(action, Action::Clone(_)) {
            fs::write(&file, "edited").unwrap();
        }
        Ok(())
    });
    assert_eq!(fs::read_to_string(file).unwrap(), "edited");
    assert!(result.unwrap_err().to_string().contains("changed"));
    if cancel && name != "missing" {
        assert!(session.backup.is_dir());
    }
    fs::write(dir.join("settings.json"), "{}").unwrap();
    super::install(&Session::open(false, Some("none".into())).unwrap());
}

#[test]
fn setup_converts_global_legacy_keys() {
    let key = "ORCH_TEST_GLOBAL_LEGACY";
    if env::var_os(key).is_none() {
        return run_isolated("setup_converts_global_legacy_keys", key, "1");
    }
    let home = env::current_dir().unwrap().join("home");
    let path = home.join(".orch/settings.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        "legacy.extra_pattern='TODO|FIXME'\nlegacy.exempt_paths=['a.js']\npr.author='mine'",
    )
    .unwrap();
    let session = Session::open(false, Some("none".into())).unwrap();
    let mut notices = vec![];
    session
        .apply_changes(&session.config, &mut |_, _, event| {
            if let Event::Notice(note) = event {
                notices.push(note.to_owned());
            }
            Ok(())
        })
        .unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains("TODO|FIXME") && text.contains("exempt") && text.contains("mine"));
    assert!(text.contains("# legacy.extra_pattern") && text.contains("# legacy.exempt_paths"));
    let notes = notices.join("\n");
    assert_eq!(
        notes.matches(".orchestration.local.toml").count(),
        1,
        "{notes}"
    );
    assert!(
        notes.contains("[[legacy.rules]]") && notes.contains("exempt ="),
        "{notes}"
    );
    let next = Session::open(false, Some("none".into())).unwrap();
    assert!(
        !next
            .facts
            .settings
            .notices
            .iter()
            .any(|n| n.contains("[[legacy.rules]]"))
    );
}
