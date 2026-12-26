use super::*;
use std::time::UNIX_EPOCH;

#[test]
fn sidebar_rewritten_between_transfer_and_activation() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let old = layout.claude().join("sidebar.txt");
    let dest = layout.orch.join("state/sidebar/sidebar.txt");
    fs::create_dir_all(layout.claude()).unwrap();
    fs::write(&old, "older").unwrap();
    resume(&layout);
    fs::File::open(&dest)
        .unwrap()
        .set_modified(UNIX_EPOCH)
        .unwrap();
    let frame = tmp.path().join("frame");
    fs::write(&frame, "newer").unwrap();
    fs::rename(frame, &old).unwrap();
    aliases::install(&layout, &layout.orch.join("setup/backups/test")).unwrap();
    assert_eq!(fs::read_link(&old).unwrap(), dest);
    assert_eq!(read(&dest).unwrap(), "newer");
    check_backups(&layout, "sidebar.txt");
}

fn check_backups(layout: &Layout, name: &str) {
    let dir = layout.orch.join("setup/backups/test/sidebar");

    let archive = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .find(|e| e.path().is_dir())
        .unwrap();
    assert_eq!(read(&archive.path().join(name)).unwrap(), "older");
}

#[test]
fn newest_sidebar_file_wins_and_the_other_survives() {
    for (name, legacy_newer) in [
        ("sidebar.txt", true),
        ("sidebar2.txt", false),
        ("agent-order-main.json", true),
        ("agent-order-0c27d383ae79553e.json", false),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let layout = fixture(tmp.path());
        let old = layout.claude().join(name);
        let dest = layout.orch.join("state/sidebar").join(name);
        fs::create_dir_all(layout.claude()).unwrap();
        fs::write(&old, "first").unwrap();
        resume(&layout);
        journal::save(&layout.orch.join("setup/journal/complete"), b"1").unwrap();
        fs::remove_file(&old).unwrap();
        let (winner, loser) = if legacy_newer {
            (&old, &dest)
        } else {
            (&dest, &old)
        };
        fs::write(winner, "newer").unwrap();
        fs::write(loser, "older").unwrap();
        fs::File::open(loser)
            .unwrap()
            .set_modified(UNIX_EPOCH)
            .unwrap();
        resume(&layout);
        assert_eq!(fs::read_link(&old).unwrap(), dest);
        assert_eq!(read(&dest).unwrap(), "newer");
        check_backups(&layout, name);
        assert_eq!(inspect(&layout).unwrap(), paths::Pairs::new());
    }
}
#[test]
fn statusline_cache_recovers_after_replacement() {
    let tmp = tempfile::tempdir().unwrap();
    let l = fixture(tmp.path());
    let old = l.claude().join("coordinator/statusline-blocks");
    let new = l.orch.join("state/usage/statusline-blocks");
    seed(&old);
    journal::record(&l, &old, &new).unwrap();
    for done in [false, true] {
        if done {
            journal::save(&l.orch.join("setup/journal/complete"), b"1").unwrap();
        }
        fs::remove_file(&old).unwrap();
        seed(&old);
        resume(&l);
        assert_eq!(fs::read_link(&old).unwrap(), new);
    }
}

#[test]
fn staged_statusline_cache_accepts_a_new_inode() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let old = layout.claude().join("coordinator/statusline-blocks");
    let dest = layout.orch.join("state/usage/statusline-blocks");
    seed(&old);
    journal::record(&layout, &old, &dest).unwrap();
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    symlink(&dest, &dest).unwrap();
    let fresh = tmp.path().join("new");
    fs::write(&fresh, "fresh").unwrap();
    fs::rename(fresh, &old).unwrap();
    resume(&layout);
    assert_eq!(fs::read_link(old).unwrap(), dest);
    assert_eq!(read(&dest).unwrap(), "fresh");
}

#[test]
fn rotated_host_link_is_repaired() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let old = layout.claude().join("chrome-pr-tabs/host.log.1");
    let log = layout.orch.join("logs/pr-tabs/host.log");
    seed(&log);
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    let backup = layout.orch.join("setup/backups/test");
    fs::create_dir_all(layout.orch.join("reports")).unwrap();
    seed(&layout.orch.join("settings.toml"));
    for dir in layout.runtime_dirs() {
        fs::create_dir_all(dir).unwrap();
    }
    symlink(log.with_extension("log.1"), &old).unwrap();
    aliases::install(&layout, &backup).unwrap();
    assert!(!aliases::missing(&layout).unwrap());
    fs::remove_file(&old).unwrap();
    symlink(&log, &old).unwrap();
    journal::save(&layout.orch.join("setup/journal/complete"), b"1").unwrap();
    resume(&layout);
    assert!(aliases::missing(&layout).unwrap());
    aliases::install(&layout, &backup).unwrap();
    assert_eq!(fs::read_link(old).unwrap(), log.with_extension("log.1"));
    assert_eq!(read(&log).unwrap(), "held");
    assert!(!aliases::missing(&layout).unwrap());
}
