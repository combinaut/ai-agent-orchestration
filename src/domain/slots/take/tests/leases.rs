use super::{World, assert_free, request, take};
use crate::domain::slots::{Happening, Interrupt, Note, Settings, Values, testing::JOB};
use std::{fs, os::unix::fs::symlink, time::Duration};

#[test]
fn live_records() {
    let mut w = World::new();
    w.settings.max = 1;
    w.add_group_member(10, 11);
    w.add_slot("pid-only", "10");
    assert_eq!(take(&w, 0).unwrap_err().exit_code(), 75);
    w.remove_slot("pid-only");
    w.add_slot("no-newline", "11");
    w.refuse_signals(11);
    w.add_link("live", "11");
    w.add_link("dead", "42");
    w.add_slot("group", "999\n10\n");
    w.add_slot("invalid", "999\n1000\nextra\n");
    w.add_slot("nul", "999\0unexpected");
    assert_eq!(w.slots().count(), Ok(3));
    assert!(w.path("dead").is_symlink());
    assert!(w.path("invalid").exists() && w.path("nul").exists());
    assert_eq!(w.slot(".dead").unwrap(), "42");
}
#[test]
fn replacing_links() {
    for dangling in [true, false] {
        let w = World::new();
        if dangling {
            symlink(".a-job", w.path("a-job")).unwrap();
        } else {
            w.add_link("a-job", "42");
        }
        w.after(1, |w| {
            assert!(!w.path("a-job").is_symlink());
            assert_eq!(w.slot("a-job").unwrap(), "500");
            w.remove_slot("a-job");
            w.end(JOB, 0);
        });
        assert_eq!(take(&w, 0), Ok(0));
        assert_eq!(w.slot(".a-job").as_deref(), (!dangling).then_some("42"));
    }
}
#[test]
fn successor_identity() {
    let mut w = World::new();
    w.after_publish(|dir| {
        let path = dir.join("a-job");
        assert_eq!(fs::read_to_string(&path).unwrap(), "500\n");
        fs::remove_file(&path).unwrap();
        fs::write(path, "600").unwrap();
        fs::create_dir(dir.join(".ids")).unwrap();
        fs::write(dir.join(".ids/a-job"), "600 next").unwrap();
    });
    assert!(take(&w, 0).is_err());
    assert_eq!(w.start_of("a-job").unwrap(), "next");
    assert!(!w.processes_in_group(JOB));
}
#[test]
fn duplicate_interrupt() {
    for interrupt in [Interrupt::Terminate, Interrupt::Hangup] {
        let w = World::new();
        w.after(1, move |w| {
            w.ignore_term(JOB);
            w.report(Happening::Interrupted(interrupt));
        });
        w.after(2, move |w| w.report(Happening::Interrupted(interrupt)));
        assert_eq!(take(&w, 0), Ok(interrupt.exit_code()));
        assert_eq!(w.events().len(), 1);
        assert!(!w.processes_in_group(JOB));
        assert_free(&w);
    }
}
#[test]
fn interrupt_at_start() {
    let w = World::new();
    w.on_start(|w| w.report(Happening::Interrupted(Interrupt::Keyboard)));
    assert_eq!(take(&w, 0), Ok(130));
    assert_free(&w);
    assert!(!w.processes_in_group(JOB));
}
#[test]
fn external_failure() {
    let w = World::new();
    let mut req = request(0);
    req.note = Note::new("");
    w.after(1, |w| {
        w.add_group_member(JOB, JOB + 1);
        w.end(JOB, 143);
    });
    assert_eq!(w.slots().take(&req, &w, |_| panic!()), Ok(143));
    assert_eq!(
        w.events(),
        ["1 SLOT FAIL a-job pid=500 code=143 elapsed=1s note=-"]
    );
    assert!(!w.processes_in_group(JOB));
    assert_free(&w);
}
#[test]
fn long_threshold() {
    for seconds in [1, 9] {
        let mut w = World::new();
        let values = Values {
            long_run: Some("008".into()),
            ..Values::default()
        };
        w.settings = Settings::resolve(values, Values::default(), &w.path("")).unwrap();
        w.after(seconds, |w| {
            assert!(w.processes_in_group(JOB));
            assert!(!w.is_locked());
            w.end(JOB, 0);
        });
        assert_eq!(take(&w, 0), Ok(0));
        assert_eq!(w.elapsed(), Duration::from_secs(seconds));
        assert_eq!(w.events().len(), usize::from(seconds > 8));
        assert_free(&w);
    }
}
#[test]
fn prune_excludes_takers() {
    let w = World::new();
    w.add_slot("old-job", "999");
    w.on_probe(|w| {
        assert!(w.is_locked() && w.path("old-job").exists());
        assert_eq!(take(w, 0).unwrap_err().exit_code(), 75);
    });
    assert_eq!(w.slots().count(), Ok(0));
    assert!(!w.path("old-job").exists());
    w.after(1, |w| w.end(JOB, 0));
    assert_eq!(take(&w, 0), Ok(0));
}
#[test]
fn early_exit_is_quiet() {
    let w = World::new();
    w.hide_starts();
    w.on_permit(|w| w.end(JOB, 0));
    assert_eq!(take(&w, 0), Ok(0));
    assert_free(&w);
    assert_eq!(w.events(), Vec::<String>::new());
}
