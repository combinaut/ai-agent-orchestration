use super::*;
use std::fs::File;

#[test]
fn cache_keeps_space_for_the_mac() {
    for free in [2048 * MIB, 2048 * MIB + 1, 4096 * MIB] {
        assert_eq!(enough(free, 1), free > 2048 * MIB);
    }
}

#[test]
fn oldest_use_goes_first_at_both_limits() {
    for (count, size, remain) in [
        (256, 1, 256),
        (512, 1, 256),
        (32, 2 * MIB, 32),
        (64, 2 * MIB, 32),
    ] {
        let temp = tempfile::tempdir().unwrap();
        populate(temp.path(), count, size);
        trim(temp.path(), SystemTime::now(), 0, 0).unwrap();
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), remain);
        assert_eq!(
            temp.path().join(format!("{:064x}.jpg", 0)).exists(),
            count == remain as u64
        );
    }
}

#[test]
fn week_old_copy_expires() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("{:064x}.jpg", 0));
    let file = File::create(&path).unwrap();
    let now = file.metadata().unwrap().modified().unwrap();
    for days in [6, 7, 14] {
        trim(dir.path(), now + Duration::from_secs(days * 86400), 0, 0).unwrap();
        assert_eq!(path.exists(), days < 7);
    }
}

fn populate(folder: &Path, count: u64, size: u64) {
    for n in 0..count {
        let path = folder.join(format!("{n:064x}.jpg"));
        let f = File::create(path).unwrap();
        f.set_len(size).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(1000 - n))
            .unwrap();
    }
}
