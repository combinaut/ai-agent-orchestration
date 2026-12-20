use std::os::unix::fs::{PermissionsExt, symlink};

use super::super::fixture::Folder;
use super::*;

#[test]
fn sidecar_replaces_existing_note_without_using_legacy_draft() {
    let folder = Folder::new();
    let name = "a-job".parse().unwrap();
    let note = folder.path(".notes/a-job");
    let target = folder.path("target");
    fs::create_dir(folder.path(".notes")).unwrap();
    fs::write(&note, "old\n").unwrap();
    fs::write(&target, "untouched").unwrap();
    let draft = folder.path(&format!(".notes/.pending.{}", std::process::id()));
    symlink(&target, &draft).unwrap();

    folder.files.save_note(&name, &Note::new("new"));

    assert_eq!(fs::read_to_string(&target).unwrap(), "untouched");
    assert_eq!(fs::read_link(draft).unwrap(), target);
    assert_eq!(fs::read_to_string(&note).unwrap(), "new\n");
    assert_eq!(note.metadata().unwrap().permissions().mode() & 0o777, 0o600);
}
