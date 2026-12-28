use super::*;
use std::os::unix::fs::PermissionsExt;

fn fixture(home: &Path) -> Layout {
    Layout {
        home: home.into(),
        orch: home.join(".orch"),
        ..Layout::default()
    }
}

fn seed(file: &Path) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, "held").unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o400)).unwrap();
}

#[test]
fn resumes_each_boundary_without_a_second_counter() {
    for stop in 0..=3 {
        let tmp = tempfile::tempdir().unwrap();
        let layout = fixture(tmp.path());
        let old = layout.claude().join("heavy-slots");
        let new = layout.orch.join("state/slots");
        seed(&old.join(".ids/held"));
        let ino = old.metadata().unwrap().ino();
        fs::create_dir_all(new.parent().unwrap()).unwrap();
        if stop >= 1 {
            journal::record(&layout, &old, &new).unwrap();
        }
        if stop >= 2 {
            symlink(&new, &new).unwrap();
        }
        if stop >= 3 {
            transfer(&layout, &old, &new, &layout.orch.join("setup/backups/test")).unwrap();
        }
        assert_eq!(old.metadata().unwrap().ino(), ino);
        resume(&layout);
        assert_eq!(new.metadata().unwrap().ino(), ino);
        assert_eq!(old.metadata().unwrap().ino(), ino);
        assert_eq!(
            new.join(".ids/held").metadata().unwrap().mode() & 0o777,
            0o400
        );
        assert_eq!(inspect(&layout).unwrap(), paths::Pairs::new());
    }
}

fn resume(layout: &Layout) {
    for (old, dest) in inspect(layout).unwrap() {
        transfer(layout, &old, &dest, &layout.orch.join("setup/backups/test")).unwrap();
    }
}

fn unrelated(old: &Path) {
    for name in [
        "sessions/id",
        "projects/id",
        "skills/mine",
        "settings.json",
        "herdr-radar/cache",
        "coordinator/other",
    ] {
        seed(&old.join(name));
    }
}

#[test]
fn moves_only_owned_paths_and_keeps_the_feed_inode() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let old = layout.claude();
    unrelated(&old);
    let feed = old.join("coordinator/watchers/prod-context/coordinator-feed.log");
    seed(&feed);
    let ino = feed.metadata().unwrap().ino();
    seed(&old.join("coordinator/notes.md"));
    seed(&old.join("coordinator/usage-cache.lock"));
    assert_eq!(inspect(&layout).unwrap().len(), 3);
    assert!(!layout.orch.exists());
    resume(&layout);
    assert_eq!(
        layout
            .orch
            .join("state/watchers/coordinator-feed.log")
            .metadata()
            .unwrap()
            .ino(),
        ino
    );
    assert_eq!(feed.metadata().unwrap().ino(), ino);
    assert_eq!(inspect(&layout).unwrap(), paths::Pairs::new());
}

#[test]
fn collision_or_unknown_link_stops_the_whole_plan() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let old = layout.claude().join("heavy-slots");
    seed(&old.join("a"));
    seed(&layout.orch.join("state/slots/b"));
    assert!(inspect(&layout).is_err());
    assert!(!old.is_symlink());
    fs::remove_dir_all(layout.orch.join("state/slots")).unwrap();
    symlink(&old, layout.claude().join("worker-reports")).unwrap();
    assert!(inspect(&layout).is_err());
    assert!(!old.is_symlink());
}

#[test]
fn legacy_only_fills_missing_files_once() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let old = layout.claude().join("coordinator/v2/bindings");
    seed(&old.join("present"));
    seed(&old.join("missing"));
    let target = layout.orch.join("state/bindings");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("present"), "current").unwrap();
    legacy::migrate(&layout).unwrap();
    assert_eq!(read(&target.join("present")).unwrap(), "current");
    assert_eq!(read(&target.join("missing")).unwrap(), "held");
    fs::remove_file(target.join("missing")).unwrap();
    legacy::migrate(&layout).unwrap();
    assert!(!target.join("missing").exists());
}

#[test]
fn completed_migration_refuses_split_state_and_replaced_parents() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let old = layout.claude().join("coordinator/worker-signals");
    seed(&old.join("question"));
    resume(&layout);
    journal::save(&layout.orch.join("setup/journal/complete"), b"1\n").unwrap();
    fs::remove_file(&old).unwrap();
    seed(&old.join("answer"));
    assert!(
        inspect(&layout)
            .unwrap_err()
            .to_string()
            .contains("move it aside")
    );
    assert_eq!(
        read(&layout.orch.join("state/signals/question")).unwrap(),
        "held"
    );
    assert_eq!(read(&old.join("answer")).unwrap(), "held");
}

#[test]
fn linked_coordinator_and_staged_impostor_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let parent = layout.claude().join("coordinator");
    seed(&layout.claude().join("heavy-slots/held"));
    symlink(tmp.path(), &parent).unwrap();
    assert!(inspect(&layout).is_err());
    fs::remove_file(parent).unwrap();
    let dest = layout.orch.join("state/slots");
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    symlink(&dest, &dest).unwrap();
    assert!(inspect(&layout).is_err());
    assert!(!layout.claude().join("heavy-slots").is_symlink());
}

#[test]
fn refuses_linked_destination_ancestors_and_broken_slot_aliases() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let old = layout.claude().join("heavy-slots");
    let dest = layout.orch.join("state/slots");
    fs::create_dir_all(&layout.orch).unwrap();
    fs::create_dir_all(layout.claude()).unwrap();
    symlink(tmp.path(), layout.orch.join("state")).unwrap();
    assert!(inspect(&layout).is_err());
    fs::remove_file(layout.orch.join("state")).unwrap();
    symlink(&dest, &old).unwrap();
    assert!(inspect(&layout).is_err());
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    symlink(tmp.path(), &dest).unwrap();
    assert!(inspect(&layout).is_err());
}

mod activation;
mod runtime;
mod targets;
