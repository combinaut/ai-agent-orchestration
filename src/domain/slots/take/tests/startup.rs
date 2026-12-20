use std::fs;
use std::io::ErrorKind;

use super::super::super::testing::{JOB, World};
use super::{assert_free, request, take};

#[test]
fn program_that_cannot_start_frees_the_lock() {
    for (kind, code) in [
        (ErrorKind::NotFound, 127),
        (ErrorKind::PermissionDenied, 126),
    ] {
        let world = World::new();
        world.fail_start(kind);
        assert_eq!(take(&world, 0).unwrap_err().exit_code(), code);
        assert_free(&world);
        assert_eq!(
            world.events(),
            [format!(
                "0 SLOT FAIL a-job pid=400 code={code} elapsed=0s note=unit tests"
            )]
        );
    }
}

#[test]
fn job_without_a_published_slot_is_ended() {
    let world = World::new();
    world.on_start(|world| fs::create_dir(world.path("a-job")).unwrap());
    assert_eq!(take(&world, 0).unwrap_err().exit_code(), 64);
    assert!(!world.processes_in_group(JOB));
    assert!(world.path("a-job").is_dir());
    assert_free(&world);
}

#[test]
fn missing_start_time_is_announced() {
    let world = World::new();
    world.hide_starts();
    world.after(1, |world| world.end(JOB, 7));
    let mut warnings = Vec::new();
    let status = world
        .slots()
        .take(&request(0), &world, |it| warnings.push(it.to_string()));
    assert_eq!(status, Ok(7));
    assert_eq!(
        warnings,
        ["heavy-slot: no start time recorded for pid 500; heavy-slot stop will refuse slot a-job"]
    );
}
