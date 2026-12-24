use super::*;
use std::time::UNIX_EPOCH;

fn install(layout: &Layout) -> Result<(), Error> {
    aliases::install(layout, &layout.orch.join("setup/backups/test"))
}

#[test]
fn late_append_files_keep_both_parts_once() {
    for (source, target) in [
        ("hooks/guard-bash.log", "logs/guard/guard-bash.log"),
        (
            "coordinator/usage-ledger.tsv",
            "state/usage/usage-ledger.tsv",
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let l = fixture(tmp.path());
        let old = l.claude().join(source);
        let dest = l.orch.join(target);
        fs::create_dir_all(parent(&old).unwrap()).unwrap();
        fs::write(&old, "first\n").unwrap();
        resume(&l);
        fs::remove_file(&old).unwrap();
        fs::write(&old, "second\n").unwrap();
        install(&l).unwrap();
        resume(&l);
        assert_eq!(fs::read_link(old).unwrap(), dest);
        assert_eq!(read(&dest).unwrap(), "first\nsecond\n");
    }
}

#[test]
fn late_snapshots_keep_the_newer_and_archive_the_older() {
    for (name, group) in [
        ("notes.md", "notes"),
        ("quota-popup.json", "state/quota"),
        ("usage-cache.lock", "state/usage"),
        ("quota-popup.lock", "state/quota"),
        ("notes.lock", "notes"),
        ("user-todo.state.json.lock", "state/todo"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let l = fixture(tmp.path());
        let old = l.claude().join("coordinator").join(name);
        let dest = l.orch.join(group).join(name);
        seed(&old);
        resume(&l);
        fs::File::open(&dest)
            .unwrap()
            .set_modified(UNIX_EPOCH)
            .unwrap();
        fs::remove_file(&old).unwrap();
        fs::write(&old, "latest").unwrap();
        install(&l).unwrap();
        assert_eq!(fs::read_link(old).unwrap(), dest);
        assert_eq!(read(&dest).unwrap(), "latest");
        let dir = l.orch.join("setup/backups/test/runtime");
        let archive = fs::read_dir(dir).unwrap().next().unwrap().unwrap();
        assert_eq!(read(&archive.path().join(name)).unwrap(), "held");
    }
}

#[test]
fn late_file_with_no_target_activates_and_resumes_from_an_alias_record() {
    for retry in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let l = fixture(tmp.path());
        let old = l.claude().join("hooks/guard-bash.log");
        let dest = l.orch.join("logs/guard/guard-bash.log");
        seed(&old);
        if retry {
            journal::alias(&l, &old, &dest).unwrap();
            resume(&l);
        }
        install(&l).unwrap();
        assert_eq!(fs::read_link(old).unwrap(), dest);
        assert_eq!(read(&dest).unwrap(), "held");
    }
}

#[test]
fn activation_refuses_a_non_runtime_pair_and_names_the_old_file() {
    let tmp = tempfile::tempdir().unwrap();
    let l = fixture(tmp.path());
    let old = l.claude().join("orchestration.toml");
    let dest = l.orch.join("settings.toml");
    seed(&old);
    seed(&dest);
    journal::record(&l, &old, &dest).unwrap();
    let err = install(&l).unwrap_err();
    assert!(err.to_string().contains(old.to_str().unwrap()));
    assert!(!old.is_symlink());
    assert_eq!(read(&old).unwrap(), "held");
    assert_eq!(read(&dest).unwrap(), "held");
}

#[test]
fn linked_log_inodes_are_not_appended_to_themselves() {
    let tmp = tempfile::tempdir().unwrap();
    let l = fixture(tmp.path());
    let old = l.claude().join("hooks/guard-bash.log");
    let dest = l.orch.join("logs/guard/guard-bash.log");
    fs::create_dir_all(parent(&old).unwrap()).unwrap();
    fs::create_dir_all(parent(&dest).unwrap()).unwrap();
    fs::write(&dest, "once\n").unwrap();
    fs::hard_link(&dest, &old).unwrap();
    install(&l).unwrap();
    assert_eq!(fs::read_link(old).unwrap(), dest);
    assert_eq!(read(&dest).unwrap(), "once\n");
}

#[test]
fn mismatched_alias_record_identifies_the_legacy_file() {
    let tmp = tempfile::tempdir().unwrap();
    let l = fixture(tmp.path());
    let old = l.claude().join("coordinator/notes.md");
    let dest = l.orch.join("notes/notes.md");
    seed(&old);
    journal::alias(&l, &old, &l.orch.join("other")).unwrap();
    let err = journal::verify(&l, &old, &dest).unwrap_err();
    assert!(err.to_string().contains(old.to_str().unwrap()));
}
