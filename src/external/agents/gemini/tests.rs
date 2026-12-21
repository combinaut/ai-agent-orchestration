use super::*;
use serde_json::{Value, json};
use std::{io, os::unix::fs::symlink};

fn contents(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
#[test]
fn private_creation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let dir = root.join("settings");
    let path = dir.join("settings.json");
    update(&path, &root).unwrap();
    assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
    assert_eq!(contents(&path), json!({"trustedWorkspaces":[root]}));
}

#[test]
fn linked_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let target = root.join("personal");
    let settings = root.join("settings.json");
    let pane = root.join("alias");
    symlink(&root, &pane).unwrap();
    fs::write(&target, r#"{"model":"é","trustedWorkspaces":["/old"]}"#).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
    symlink(&target, &settings).unwrap();
    let original = File::open(&target).unwrap();
    update(&settings, &pane).unwrap();
    assert!(settings.is_symlink());
    let first = snapshot(&target).unwrap();
    assert_ne!(
        first.version.unwrap()[1],
        original.metadata().unwrap().ino()
    );
    assert_eq!(first.mode, 0o640);
    assert_eq!(
        contents(&target),
        json!({"model":"é","trustedWorkspaces":["/old",root]})
    );
    update(&settings, &pane).unwrap();
    assert!(snapshot(&target).unwrap() == first);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 4);
}

#[test]
fn invalid_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    for input in [
        "{",
        "[]",
        r#"{"a":1,"a":2}"#,
        r#"{"permissions":{"deny":[],"deny":1}}"#,
        r#"{"trustedWorkspaces":{}}"#,
    ] {
        fs::write(&path, input).unwrap();
        assert!(update(&path, tmp.path()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), input);
    }
}

#[test]
fn interrupted_save() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    fs::write(&path, "{}").unwrap();
    let error = update_with(
        &path,
        tmp.path(),
        |_| Err(io::ErrorKind::StorageFull.into()),
    )
    .unwrap_err();
    assert!(matches!(error,Error::Io(e) if e.kind()==io::ErrorKind::StorageFull));
    assert_eq!(contents(&path), json!({}));
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
    let error = update_with(&path, tmp.path(), |file| {
        file.sync_all()?;
        let saved = path.with_extension("saved");
        fs::write(&saved, r#"{"model":"new"}"#)?;
        fs::rename(saved, &path)
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "settings changed during update");
    assert_eq!(contents(&path), json!({"model":"new"}));
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
}

#[test]
fn concurrent_trust() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let path = root.join("settings.json");
    let dirs = [root.join("a"), root.join("b")];
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        for dir in &dirs {
            fs::create_dir(dir).unwrap();
            scope.spawn(|| {
                barrier.wait();
                update(&path, dir).unwrap();
            });
        }
    });
    let mut trusted: Vec<PathBuf> =
        serde_json::from_value(contents(&path)["trustedWorkspaces"].take()).unwrap();
    trusted.sort();
    assert_eq!(trusted, dirs);
}
