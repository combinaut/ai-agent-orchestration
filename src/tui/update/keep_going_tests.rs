use super::{App, Document, Job, Mode, tests::render};
use crate::external::update::advisor::Advice;
use std::{
    process::{ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const LINE: &str = "You can close this. The update keeps going.";
const CHECKING: &str = "Checking model and tool updates...";

#[test]
fn hint_stays_inside_the_settings_page_beside_the_sidebar() {
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let mut app = super::demo_offer();
    let (job, gate) = gated_job("read _");
    app.job = Some(job);
    let mut terminal = Terminal::new(TestBackend::new(72, 14)).unwrap();
    terminal
        .draw(|frame| app.paint_tab(frame, Rect::new(23, 0, 49, 14)))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let row = (0..72)
        .map(|x| buffer[(x, 13)].symbol())
        .collect::<String>();
    assert_eq!(row.trim_end(), format!("{}{}", " ".repeat(24), LINE));
    drop(gate);
    wait_done(&mut app);
}

fn midpoint_twice(screen: &str, label: &str) -> usize {
    let row = screen.lines().find(|row| row.contains(label)).unwrap();
    2 * row.find(label).unwrap() + label.len()
}

fn assert_centered(app: &mut App, hint: &str) {
    for width in [70, 71] {
        let screen = render(app, width, 14);
        let center = match app.mode {
            Mode::Tab => usize::from(width),
            _ => midpoint_twice(&screen, "esc close"),
        };
        assert!(
            midpoint_twice(&screen, hint).abs_diff(center) <= 2,
            "{screen}"
        );
    }
}

#[test]
fn narrow_hints_start_at_the_inner_edge() {
    let mut app = super::demo_offer();
    app.advice = Some(thread::spawn(Advice::default));
    app.apply();
    let (job, gate) = gated_job("read _");
    app.job = Some(job);
    let screen = render(&mut app, 24, 14);
    for hint in [CHECKING, LINE] {
        let expected = format!("  {}", hint[..20].trim_end());
        assert!(screen.lines().any(|row| row == expected), "{screen}");
    }
    drop(gate);
    wait_done(&mut app);
}

fn gated_job(script: &str) -> (Job, ChildStdin) {
    let reader = tempfile::NamedTempFile::new().unwrap();
    let log = reader.reopen().unwrap();
    let mut child = Command::new("/bin/sh")
        .args(["-c", script])
        .stdin(Stdio::piped())
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    (Job::spawn_test(child, reader.into_file()), stdin)
}

fn wait_done(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.updating() {
        assert!(Instant::now() < deadline, "job did not finish");
        app.poll();
        thread::yield_now();
    }
}

fn assert_job_finishes(app: &mut App, script: &str, expected: &str) {
    let (job, gate) = gated_job(script);
    app.tag = None;
    app.job = Some(job);
    app.doc = Document::message("Updating...");
    let running = render(app, 70, 14);
    assert!(running.contains(LINE), "{running}");
    assert_centered(app, LINE);
    drop(gate);
    wait_done(app);
    let after = render(app, 70, 14);
    assert!(after.contains(expected), "{after}");
    assert!(!after.contains(LINE), "{after}");
}

#[test]
fn keep_going_line_tracks_before_running_and_finished_states() {
    for mode in [Mode::Popup, Mode::Tab] {
        let mut app = super::demo_offer();
        app.mode = mode;
        assert!(!render(&mut app, 70, 14).contains(LINE));

        let (tx, rx) = mpsc::channel::<()>();
        app.advice = Some(thread::spawn(move || {
            let _ = rx.recv();
            Advice::default()
        }));
        app.apply();
        assert!(app.pending && !app.updating());
        let waiting = render(&mut app, 70, 14);
        assert!(waiting.contains("Checking model and tool updates"));
        assert_centered(&mut app, CHECKING);
        assert!(!waiting.contains(LINE), "{waiting}");
        drop(tx);
        app.advice.take().unwrap().join().unwrap();

        app.pending = false;
        assert_job_finishes(&mut app, "read _; echo 'Updated.'", "Updated.");
        assert_job_finishes(&mut app, "read _; exit 1", "Update failed");
    }
}
