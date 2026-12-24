use super::*;
use crate::domain::settings::{Setting, settings};
use std::sync::{Arc, Barrier};

#[test]
fn replacement_rejects_concurrent_creation_and_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "other").unwrap();
    for expected in [None, Some("original")] {
        assert!(!replace(&path, "mine", expected).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "other");
    }
}

fn spawn_write(
    dir: &Path,
    path: PathBuf,
    setting: &'static Setting,
    val: &str,
    gate: Arc<Barrier>,
) -> std::thread::JoinHandle<Result<()>> {
    let store = FileStore {
        claude_settings: dir.join("claude.json"),
        path,
        coordinator: dir.join("state"),
        default: false,
    };
    let mut draft = Draft::default();
    draft.load(TEMPLATE).unwrap();
    draft.stage(setting, val).unwrap();
    std::thread::spawn(move || {
        gate.wait();
        store.write(&mut draft, &[setting])
    })
}

#[test]
fn concurrent_writes_preserve_both_settings() {
    let blocks = settings().find(|s| s.key == "statusline.blocks").unwrap();
    let popup = settings().find(|s| s.key == "herdr.todo_popup").unwrap();
    for _ in 0..40 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, TEMPLATE).unwrap();
        let gate = Arc::new(Barrier::new(2));
        let a = spawn_write(dir.path(), path.clone(), blocks, "context", gate.clone());
        let b = spawn_write(dir.path(), path.clone(), popup, "0", gate);
        a.join().unwrap().unwrap();
        b.join().unwrap().unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(
            saved.contains("[\"context\"]") && saved.contains("todo_popup = false"),
            "{saved}"
        );
    }
}
