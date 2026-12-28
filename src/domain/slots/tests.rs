use super::testing::World;
use super::*;

#[test]
fn list_shows_note_age_and_state() {
    let world = World::new();
    world.add_process(12);
    world.add_slot("a-live", "12");
    world.set_note("a-live", "unit tests");
    world.add_slot("a-stale", "13");
    world.add_slot("a-empty", "");
    world.sleep(Duration::from_secs(7));
    assert_eq!(
        world.slots().list().unwrap(),
        [
            "a-empty pid=invalid age=7s note=- stale",
            "a-live pid=12 age=7s note=unit tests live",
            "a-stale pid=13 age=7s note=- stale",
        ]
    );
    assert_eq!(world.slot_names().len(), 3);
}

#[test]
fn list_skips_oversized_and_nonregular_notes() {
    let world = World::new();
    world.add_process(12);
    world.add_slot("b-job", "12");
    world.set_note("b-job", &"x".repeat(257));
    assert!(world.slots().list().unwrap()[0].contains("note=- "));
    world.remove_slot(".notes/b-job");
    std::fs::create_dir(world.path(".notes/b-job")).unwrap();
    assert!(world.slots().list().unwrap()[0].contains("note=- "));
    assert_eq!(world.slots().count(), Ok(1));
}

#[test]
fn count_keeps_live_and_unclear_records_and_removes_dead_ones() {
    let world = World::new();
    world.add_process(12);
    world.add_group_member(40, 41);
    for (name, content) in [
        ("a-pid", "12 999"),
        ("a-group", "999 40"),
        ("a-group-of-pid", "40"),
        ("a-malformed-live", "12 unknown"),
        ("a-malformed", "999 unknown"),
        ("a-three-words", "999 998 x"),
        ("a-dead", "999 998"),
        ("a-dead-pid", "999"),
    ] {
        world.add_slot(name, content);
    }
    world.add_link("a-live-link", "12");
    world.add_link("a-dead-link", "999");
    world.set_note("a-dead", "old");
    assert_eq!(world.slots().count(), Ok(5));
    assert_eq!(
        world.slot_names(),
        [
            "a-dead-link",
            "a-group",
            "a-group-of-pid",
            "a-live-link",
            "a-malformed",
            "a-malformed-live",
            "a-pid",
            "a-three-words",
        ]
    );
    assert_eq!(world.note("a-dead"), None);
    assert!(!world.is_locked());
}

#[test]
fn lock_retry_uses_jitter_and_stops_at_the_deadline() {
    let world = World::new();
    world.hold_lock();
    let mut pauses = Vec::new();
    let deadline = world.now() + Duration::from_millis(90);
    let lock = world
        .slots()
        .lock(deadline, |time| {
            pauses.push(time.as_millis());
            world.sleep(time);
            Ok(())
        })
        .unwrap();
    assert!(lock.is_none());
    assert_eq!(pauses, [75, 15]);
}

#[test]
fn count_gives_up_on_a_held_lock() {
    let world = World::new();
    world.add_slot("a-dead", "999");
    world.hold_lock();
    let error = world.slots().count().unwrap_err();
    assert_eq!(error.exit_code(), 75);
    assert_eq!(world.elapsed(), LOCK_MAX_AGE);
    assert_eq!(world.slot_names(), ["a-dead"]);
}
