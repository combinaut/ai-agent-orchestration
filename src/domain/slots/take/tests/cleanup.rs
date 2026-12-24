use std::time::Duration;

use super::super::super::testing::{JOB, World};
use super::super::super::{Happening, Interrupt, Signal};
use super::{assert_free, take};

#[test]
fn process_forked_during_the_kill_is_killed_too() {
    let world = World::new();
    world.on_signal(Signal::Kill, |world| world.add_group_member(JOB, JOB + 1));
    world.after(1, |world| {
        world.ignore_term(JOB);
        world.report(Happening::Interrupted(Interrupt::Terminate));
    });
    assert_eq!(take(&world, 0), Ok(143));
    assert!(!world.processes_in_group(JOB));
}

#[test]
fn process_left_behind_is_ended_without_a_line() {
    let world = World::new();
    world.after(1, |world| {
        world.add_group_member(JOB, JOB + 1);
        world.end(JOB, 0);
    });
    assert_eq!(take(&world, 0), Ok(0));
    assert!(!world.processes_in_group(JOB));
    assert_eq!(world.events().len(), 0);
}

#[test]
fn cleanup_checks_birth_before_term_and_each_kill() {
    fn replace(w: &World) {
        w.add_process(JOB);
        w.set_start(JOB, Some("later"));
    }
    fn after_exit(w: &World) {
        w.end(JOB, 0);
        replace(w);
    }
    fn during_grace(w: &World) {
        w.ignore_term(JOB);
        w.report(Happening::Interrupted(Interrupt::Terminate));
        w.after(1, replace);
    }
    for scenario in [after_exit as fn(&World), during_grace] {
        let world = World::new();
        world.after(1, scenario);
        let _ = take(&world, 0).unwrap();
        assert!(world.processes_in_group(JOB));
        assert_eq!(world.slot("a-job").as_deref(), Some("500"));
    }
}

#[test]
fn cleanup_checks_slot_file_and_saved_start() {
    fn new_slot(w: &World) {
        w.remove_slot("a-job");
        w.add_slot("a-job", "500");
    }
    fn new_birth(w: &World) {
        w.set_saved_start("a-job", "500", "new");
    }
    for replace in [new_slot as fn(&World), new_birth] {
        let world = World::new();
        world.after(1, move |w| {
            w.end(JOB, 0);
            replace(w);
        });
        assert_eq!(take(&world, 0), Ok(0));
        assert!(world.slot("a-job").is_some());
    }
}

#[test]
fn surviving_group_retains_capacity() {
    let world = World::new();
    world.after(1, |w| {
        w.add_group_member(JOB, JOB + 1);
        w.refuse_signals(JOB + 1);
        w.end(JOB, 0);
    });
    assert_eq!(take(&world, 0), Ok(0));
    assert_eq!(world.slots().count(), Ok(1));
    assert_eq!(world.elapsed(), Duration::from_secs(12));
}

#[test]
fn slot_of_a_successor_is_left_alone() {
    let world = World::new();
    world.after(1, |world| {
        world.add_slot("a-job", "424242");
        world.set_note("a-job", "theirs");
        world.end(JOB, 0);
    });
    assert_eq!(take(&world, 0), Ok(0));
    assert_eq!(world.slot("a-job").unwrap(), "424242");
    assert_eq!(world.note("a-job").unwrap(), "theirs");
}

#[test]
fn held_lock_at_the_end_keeps_the_slot_and_the_status() {
    let world = World::new();
    world.after(1, |world| {
        world.hold_lock();
        world.add_group_member(JOB, JOB + 1);
        world.end(JOB, 42);
    });
    assert_eq!(take(&world, 0), Ok(42));
    assert_eq!(world.elapsed(), Duration::from_secs(2));
    assert!(world.slot("a-job").is_some());
    assert!(!world.processes_in_group(JOB));
}

#[test]
fn lock_freed_during_cleanup_is_used() {
    let world = World::new();
    world.after(1, |world| {
        world.hold_lock();
        world.end(JOB, 0);
    });
    world.after(1, World::free_lock);
    assert_eq!(take(&world, 0), Ok(0));
    assert_free(&world);
}
