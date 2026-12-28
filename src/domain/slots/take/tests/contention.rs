use super::{World, assert_free, take};
use crate::domain::slots::{Clock, testing::JOB};
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

fn hold(w: &World, reclaim: bool) {
    if reclaim {
        w.add_slot(".lock/pid", "999");
        let dir = w.path(".lock-reclaim");
        fs::create_dir(&dir).unwrap();
        fs::File::open(dir).unwrap().set_modified(w.now()).unwrap();
    } else {
        w.hold_lock();
    }
}

#[test]
fn repeated_contention() {
    for reclaim in [false, true] {
        let w = World::new();
        hold(&w, reclaim);
        assert_eq!(take(&w, 0).unwrap_err().exit_code(), 75);
        assert_eq!(w.elapsed(), Duration::ZERO);
        w.after(1, move |w| {
            release(w, reclaim);
            hold(w, reclaim);
        });
        w.after(2, move |w| {
            release(w, reclaim);
        });
        w.after(3, |w| {
            assert_eq!(w.start_of("a-job").unwrap(), "start-500");
            w.end(JOB, 0);
        });
        assert_eq!(take(&w, 4), Ok(0));
        assert_free(&w);
    }
}
#[test]
fn reclaim_deadline() {
    let w = World::new();
    hold(&w, true);
    assert_eq!(take(&w, 1).unwrap_err().exit_code(), 75);
    assert_eq!(w.elapsed(), Duration::from_secs(1));
    w.sleep(Duration::from_secs(30));
    w.after(1, |w| w.end(JOB, 0));
    assert_eq!(take(&w, 0), Ok(0));
    assert_free(&w);
    w.add_slot(".lock/pid", "999");
    w.add_slot(&format!(".lock.stale.{}/held", std::process::id()), "x");
    assert_eq!(take(&w, 0).unwrap_err().exit_code(), 75);
}
#[test]
fn denied_creation() {
    for state in ["initial", "admission", "reclaim"] {
        let w = World::new();
        if state != "initial" {
            w.add_slot(".lock.rust", "");
        }
        if state == "reclaim" {
            w.add_slot(".lock/pid", "999");
        }
        fs::set_permissions(w.path(""), fs::Permissions::from_mode(0o500)).unwrap();
        let result = take(&w, 0);
        fs::set_permissions(w.path(""), fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(result.unwrap_err().exit_code(), 73);
        assert!(!w.processes_in_group(JOB));
        assert_eq!(w.elapsed(), Duration::ZERO);
    }
}

fn release(w: &World, reclaim: bool) {
    if reclaim {
        fs::remove_dir(w.path(".lock-reclaim")).unwrap();
    } else {
        w.free_lock();
    }
}
