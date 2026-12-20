use std::time::Duration;

use super::super::super::testing::{JOB, World};
use super::super::super::{Clock, Happening, Interrupt};
use super::{assert_free, take};

#[test]
fn full_house_ends_with_need_slot_and_one_wait_line() {
    let mut world = World::new();
    world.settings.max = 1;
    world.add_process(12);
    world.add_slot("b-holder", "12");
    let error = take(&world, 1800).unwrap_err();
    assert_eq!(error.exit_code(), 75);
    assert_eq!(
        error.to_string(),
        "NEED SLOT: a-job waited 1800s for one of 1 heavy slots"
    );
    assert_eq!(world.elapsed(), Duration::from_mins(30));
    assert_eq!(
        world.events(),
        ["0 SLOT WAIT a-job pid=400 slots=1/1 note=unit tests"]
    );
    assert_eq!(world.slot_names(), ["b-holder"]);
}

#[test]
fn waiting_job_runs_when_a_place_gets_free() {
    let mut world = World::new();
    world.settings.max = 1;
    world.add_process(12);
    world.add_slot("b-holder", "12");
    world.after(12, |world| world.end(12, 0));
    world.after(20, |world| world.end(JOB, 0));
    assert_eq!(take(&world, 40), Ok(0));
    assert_eq!(world.events().len(), 1);
    assert_eq!(world.slot_names().len(), 0);
}

#[test]
fn unreadable_slot_holds_its_place() {
    use std::os::unix::fs::PermissionsExt;
    let mut world = World::new();
    world.settings.max = 1;
    world.add_process(12);
    world.sleep(Duration::from_secs(60));
    world.add_slot("b-job", "12");
    std::fs::set_permissions(world.path("b-job"), PermissionsExt::from_mode(0o000)).unwrap();
    world.sleep(Duration::from_secs(7));
    assert_eq!(
        world.slots().list().unwrap(),
        ["b-job pid=unreadable age=7s note=- live"]
    );
    assert_eq!(world.slots().count(), Ok(1));
    assert_eq!(take(&world, 0).unwrap_err().exit_code(), 75);
}

#[test]
fn non_slots_leave_capacity_free() {
    let mut world = World::new();
    world.settings.max = 1;
    std::fs::create_dir(world.path("a-dir")).unwrap();
    std::os::unix::fs::symlink("/dev/null", world.path("a-device")).unwrap();
    world.add_slot("large-job", &"9".repeat(65537));
    assert_eq!(world.slots().list().unwrap(), Vec::<String>::new());
    assert_eq!(world.slots().count(), Ok(0));
    world.after(1, |world| world.end(JOB, 0));
    assert_eq!(take(&world, 0), Ok(0));
}

#[test]
fn dead_slots_do_not_take_a_place() {
    let mut world = World::new();
    world.settings.max = 1;
    world.add_slot("b-dead", "12");
    world.after(1, |world| world.end(JOB, 0));
    assert_eq!(take(&world, 0), Ok(0));
}

#[test]
fn wait_limit_bounds_a_held_lock() {
    for wait in [0, 5] {
        let world = World::new();
        world.hold_lock();
        assert_eq!(take(&world, wait).unwrap_err().exit_code(), 75);
        assert_eq!(world.elapsed(), Duration::from_secs(wait));
    }
}

#[test]
fn used_name_is_refused() {
    for (content, message) in [
        ("12", "heavy-slot: slot a-job is already live (pid 12)"),
        ("rubbish", "heavy-slot: slot a-job already exists"),
    ] {
        let world = World::new();
        world.add_process(12);
        world.add_slot("a-job", content);
        let error = take(&world, 0).unwrap_err();
        assert_eq!(
            (error.exit_code(), error.to_string()),
            (65, message.to_owned())
        );
        assert_eq!(world.slot("a-job").unwrap(), content);
    }
}

#[test]
fn only_a_dead_link_gives_its_name_away() {
    for (content, status) in [("999", Ok(0)), ("999 unknown", Err(65)), ("12", Err(65))] {
        let world = World::new();
        world.add_process(12);
        world.add_link("a-job", content);
        world.after(1, |world| world.end(JOB, 0));
        let result = take(&world, 0).map_err(|error| error.exit_code());
        assert_eq!(result, status);
    }
}

#[test]
fn signal_while_waiting_starts_no_job() {
    let mut world = World::new();
    world.settings.max = 1;
    world.add_process(12);
    world.add_slot("b-holder", "12");
    world.after(2, |world| {
        world.report(Happening::Interrupted(Interrupt::Terminate));
    });
    assert_eq!(take(&world, 60).unwrap_err().exit_code(), 143);
    assert!(!world.is_locked());
    assert_eq!(world.slot_names(), ["b-holder"]);
}

#[test]
fn lost_lock_requires_fresh_admission() {
    let world = World::new();
    world.displace_on_start();
    world.after(1, |w| {
        assert!(!w.processes_in_group(JOB));
        assert!(w.slot("a-job").is_none());
        w.free_lock();
    });
    world.after(2, |w| w.end(JOB, 42));
    assert_eq!(take(&world, 4), Ok(42));
    assert_free(&world);
}
