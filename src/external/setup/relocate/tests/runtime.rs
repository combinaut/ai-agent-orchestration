use super::*;
use std::time::UNIX_EPOCH;

fn check_backups(layout: &Layout, name: &str) {
    let dir = layout.orch.join("setup/backups/migration");
    assert_eq!(read(&dir.join(name)).unwrap(), "first");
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
