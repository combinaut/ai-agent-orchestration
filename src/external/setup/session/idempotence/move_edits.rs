use super::{Error, Event, Session, env, fs, run_isolated};
use crate::domain::setup::Action;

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
