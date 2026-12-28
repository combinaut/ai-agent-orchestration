use std::time::Duration;

use super::super::super::testing::{JOB, World};
use super::super::super::{Happening, Interrupt};
use super::{assert_free, take};

#[test]
fn job_holds_its_slot_until_it_ends() {
    let world = World::new();
    world.after(5, |world| {
        assert_eq!(world.slot("a-job").unwrap(), "500");
        assert_eq!(world.note("a-job").unwrap(), "unit tests");
        assert_eq!(world.start_of("a-job").unwrap(), "start-500");
        assert!(!world.is_locked());
        world.end(JOB, 0);
    });
    assert_eq!(take(&world, 0), Ok(0));
    assert_free(&world);
    assert_eq!(world.events().len(), 0);
}

#[test]
fn failing_job_writes_one_line_and_keeps_its_status() {
    for code in [3, 137, 143] {
        let world = World::new();
        world.after(93, move |world| world.end(JOB, code));
        assert_eq!(take(&world, 0), Ok(code));
        assert_eq!(
            world.events(),
            [format!(
                "93 SLOT FAIL a-job pid=500 code={code} elapsed=93s note=unit tests"
            )]
        );
        assert_free(&world);
    }
}

#[test]
fn signal_ends_the_whole_group() {
    for (interrupt, code) in [
        (Interrupt::Hangup, 129),
        (Interrupt::Keyboard, 130),
        (Interrupt::Terminate, 143),
    ] {
        let world = World::new();
        world.after(3, |world| world.add_group_member(JOB, JOB + 1));
        world.after(12, move |world| {
            world.report(Happening::Interrupted(interrupt));
        });
        assert_eq!(take(&world, 0), Ok(code));
        assert_eq!(
            world.events(),
            [format!(
                "12 SLOT KILLED a-job pid=500 code={code} elapsed=12s note=unit tests"
            )]
        );
        assert!(!world.processes_in_group(JOB));
        assert_free(&world);
    }
}

#[test]
fn stubborn_job_is_killed_after_the_grace() {
    let world = World::new();
    world.after(1, |world| {
        world.ignore_term(JOB);
        world.report(Happening::Interrupted(Interrupt::Terminate));
    });
    world.after(4, |world| {
        world.report(Happening::Interrupted(Interrupt::Hangup));
    });
    assert_eq!(take(&world, 0), Ok(143));
    assert_eq!(world.elapsed(), Duration::from_secs(11));
    assert_eq!(world.events().len(), 1);
    assert_free(&world);
}

#[test]
fn long_run_writes_one_line() {
    for (limit, lines) in [(None, 0), (Some(100), 1), (Some(7200), 0)] {
        let mut world = World::new();
        world.settings.long_run = limit.map(Duration::from_secs);
        world.after(3600, |world| world.end(JOB, 0));
        assert_eq!(take(&world, 0), Ok(0));
        let line = "100 SLOT RUNLONG a-job pid=500 elapsed=100s note=unit tests";
        assert_eq!(world.events(), vec![line; lines]);
    }
}

#[test]
fn long_run_threshold_caps_the_first_wait_at_thirty_seconds() {
    let mut world = World::new();
    world.settings.long_run = Some(Duration::from_secs(90));
    world.after(1, |world| world.end(JOB, 0));
    assert_eq!(take(&world, 0), Ok(0));
    assert_eq!(world.first_job_wait(), Some(Duration::from_secs(30)));
}
