use super::super::testing::{JOB, World, id};
use super::*;

const START: &str = "start-500";

/// A live job with its slot; the slot goes when the job ends.
fn world() -> World {
    let world = World::new();
    world.add_process(JOB);
    world.add_slot("a-job", "500");
    world.set_saved_start("a-job", "500", START);
    world
}

fn stop(world: &World) -> (Result<(), SlotError>, Vec<String>) {
    let mut steps = Vec::new();
    let name = "a-job".parse().unwrap();
    let result = world.slots().stop(&name, |step| steps.push(step));
    (result, steps)
}

fn is_live(world: &World) -> bool {
    world.is_live(id(JOB))
}

#[test]
fn stop_sends_term_and_waits_for_the_take() {
    let world = world();
    world.after(3, |world| world.remove_slot("a-job"));
    assert_eq!(
        stop(&world),
        (
            Ok(()),
            vec![
                "sent TERM to pid 500 (program)".into(),
                "pid 500 stopped; slot removed".into(),
            ]
        )
    );
}

#[test]
fn stubborn_job_gets_kill_after_the_grace() {
    let world = world();
    world.ignore_term(JOB);
    world.after(12, |world| world.remove_slot("a-job"));
    let (result, steps) = stop(&world);
    assert_eq!(result, Ok(()));
    assert_eq!(steps[1], "sent KILL to pid 500 after 10s");
    assert!(!is_live(&world));
}

#[test]
fn kill_is_withheld_when_the_slot_changes() {
    let changes: [fn(&World); 3] = [
        |world| {
            world.set_start(JOB, Some("later"));
            world.set_saved_start("a-job", "500", "later");
        },
        |world| world.set_saved_start("a-job", "500", "changed"),
        |world| {
            world.add_process(12);
            world.add_slot("a-job", "12");
            world.set_saved_start("a-job", "12", "start-12");
        },
    ];
    for change in changes {
        let world = world();
        world.ignore_term(JOB);
        world.on_signal(Signal::Terminate, change);
        let error = stop(&world).0.unwrap_err();
        assert_eq!(error.exit_code(), 65);
        assert_eq!(
            error.to_string(),
            "heavy-slot: stop a-job: no KILL: the slot no longer matches pid 500"
        );
        assert!(is_live(&world));
    }
}

type RefusalCase = (fn(&World), &'static str);

fn refusal_cases() -> [RefusalCase; 6] {
    [
        (
            |world| world.add_slot("a-job", "999"),
            "pid 999 is not running",
        ),
        (
            |world| world.add_slot("a-job", ""),
            "pid missing is not running",
        ),
        (
            |world| world.set_saved_start("a-job", "999", START),
            "the start time record is for pid 999, the slot holds pid 500",
        ),
        (
            |world| world.set_start(JOB, None),
            "cannot read the start time of pid 500",
        ),
        (
            |world| world.set_start(JOB, Some("start-501")),
            "pid 500 has another start time (pid reused)",
        ),
        (|world| world.refuse_signals(JOB), "cannot signal pid 500"),
    ]
}

#[test]
fn unproven_pid_gets_no_signal() {
    for (change, reason) in refusal_cases() {
        let world = world();
        change(&world);
        let (result, steps) = stop(&world);
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), 65);
        assert_eq!(
            error.to_string(),
            format!("heavy-slot: stop a-job: refused: {reason}; nothing signalled")
        );
        assert_eq!(steps.len(), 0);
        assert!(is_live(&world));
    }
}

#[test]
fn slot_without_a_saved_start_is_refused() {
    let world = World::new();
    world.add_process(JOB);
    world.add_slot("a-job", "500");
    let error = stop(&world).0.unwrap_err().to_string();
    assert!(error.contains("no start time is recorded for pid 500"));
    assert!(is_live(&world));
}

#[test]
fn job_that_ends_first_counts_as_stopped() {
    let world = world();
    world.end_on_signal(JOB);
    world.after(1, |world| world.remove_slot("a-job"));
    let (result, steps) = stop(&world);
    assert_eq!(result, Ok(()));
    assert_eq!(
        steps,
        ["pid 500 ended before TERM", "pid 500 stopped; slot removed"]
    );
}

#[test]
fn slot_that_stays_is_an_error() {
    let world = world();
    let error = stop(&world).0.unwrap_err();
    assert_eq!(error.exit_code(), 1);
    assert_eq!(world.elapsed(), Duration::from_secs(15));
    assert!(error.to_string().contains("slot file still holds pid 500"));
}

#[test]
fn unknown_name_is_a_usage_error() {
    let error = stop(&World::new()).0.unwrap_err();
    assert_eq!(error.exit_code(), 64);
    assert_eq!(error.to_string(), "heavy-slot: no slot named a-job");
}

#[test]
fn ended_at_grace() {
    let world = world();
    world.ignore_term(JOB);
    world.after(10, |w| {
        w.end(JOB, 0);
        w.remove_slot("a-job");
    });
    let (result, steps) = stop(&world);
    assert_eq!(result, Ok(()));
    assert_eq!(
        steps,
        [
            "sent TERM to pid 500 (program)",
            "pid 500 stopped; slot removed"
        ]
    );
}
