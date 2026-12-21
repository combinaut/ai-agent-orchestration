use std::fs;
use std::process::Command;

use rustix::process::Signal;

use super::sandbox::{Sandbox, Tool};
use super::support::output;
use super::taker::Taker;

/// Holds its slot with a second process in its group.
pub(super) const PAIR: &str = "sleep 20 & echo $$; wait";

#[test]
fn signal_ends_every_process_of_the_job() {
    for (signal, status) in [(Signal::HUP, 129), (Signal::INT, 130), (Signal::TERM, 143)] {
        let sandbox = Sandbox::new();
        let taker = sandbox.start(Tool::New, PAIR);
        taker.signal(signal);
        assert_eq!(taker.finish(), status);
        assert!(!sandbox.slot_file("a-job").exists());
        let events = fs::read_to_string(sandbox.slot_file(".events")).unwrap();
        assert_eq!(events.lines().count(), 1);
        assert!(events.contains(&format!(" code={status} ")), "{events}");
    }
}

#[test]
fn job_that_ignores_term_is_killed() {
    let sandbox = Sandbox::new();
    let script = format!("trap '' TERM; {PAIR}");
    let mut take = sandbox.take(Tool::New, "a-job", &script);
    let mut taker = Taker::new(take.env("ORCH_HEAVY_SLOTS_KILL_GRACE", "0"));
    assert!(taker.got_a_place());
    taker.signal(Signal::TERM);
    assert_eq!(taker.finish(), 143);
}

#[test]
fn process_left_behind_by_the_job_is_ended() {
    let sandbox = Sandbox::new();
    let mut taker = Taker::new(&mut sandbox.take(Tool::New, "a-job", "sleep 20 & echo $$"));
    assert!(taker.got_a_place());
    assert_eq!(taker.finish(), 0);
}

fn inherited_ignore(launcher: &str, signal: &str) {
    let sandbox = Sandbox::new();
    let script = format!("kill -{signal} $$ && kill -{signal} $PPID && exit 42");
    let take = sandbox.take(Tool::New, "ignored-job", &script);
    let mut shell = Command::new("sh");
    shell
        .args(["-c", launcher, "sh"])
        .arg(take.get_program())
        .args(take.get_args());
    let result = output(&mut sandbox.configure(shell));
    assert_eq!(result.status.code(), Some(42), "{result:?}");
}

#[test]
fn nohup_keeps_hangup_ignored_in_taker_and_job() {
    inherited_ignore(r#"exec nohup "$@""#, "HUP");
}

#[test]
fn background_keeps_interrupt_ignored_in_taker_and_job() {
    inherited_ignore(r#""$@" & wait $!"#, "INT");
}

#[test]
fn ignored_signals_need_no_handler() {
    inherited_ignore(r#"trap '' HUP INT TERM; exec "$@""#, "TERM");
}
