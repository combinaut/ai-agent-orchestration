use std::fs;
use std::process::Command;

use super::sandbox::{HOLD, NO_PROCESS, Sandbox, Tool};
use super::support::output;

#[test]
fn one_of_many_alias_and_direct_takers_gets_the_free_place() {
    let sandbox = Sandbox::new();
    let lock = sandbox.slot_file(".lock");
    fs::create_dir_all(&lock).unwrap();
    fs::write(lock.join("pid"), NO_PROCESS).unwrap();
    let tools = [Tool::Alias, Tool::New].repeat(4);
    assert_eq!(sandbox.race(&tools, "1"), 1);
}

#[test]
fn two_rust_takers_share_one_place() {
    assert_eq!(Sandbox::new().race(&[Tool::New; 2], "1"), 1);
}

#[test]
fn twice_the_cap_of_takers_fills_every_place_once() {
    assert_eq!(Sandbox::new().race(&[Tool::New; 8], "4"), 4);
}

#[test]
fn fifo_note_does_not_block_list_or_admission() {
    let s = Sandbox::new();
    let taker = s.start(Tool::New, HOLD);
    let note = s.slot_file(".notes/a-job");
    fs::remove_file(&note).unwrap();
    assert!(output(Command::new("mkfifo").arg(&note)).status.success());
    let list = s.run(Tool::New, &["list"]);
    assert!(list.stdout.ends_with(b"note=- live\n"));
    let mut command = s.command(Tool::New);
    command.env("ORCH_HEAVY_SLOTS_MAX", "1").args([
        "take",
        "b-job",
        "--wait-max",
        "0",
        "--",
        "true",
    ]);
    assert_eq!(output(&mut command).status.code(), Some(75));
    assert_eq!(taker.finish(), 0);
}
