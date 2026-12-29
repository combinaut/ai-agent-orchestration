use super::{App, Document, Job, Mode};
use crate::{external::update::advisor::Advice, tui::window::Panel};
use ratatui::{Terminal, backend::TestBackend};
use std::{
    process::{ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const LINE: &str = "You can close this. The update keeps going.";

fn render(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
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
    app.job = Some(job);
    app.doc = Document::message("Updating...");
    let running = render(app, 70, 14);
    assert!(running.contains(LINE), "{running}");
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
        assert!(!waiting.contains(LINE), "{waiting}");
        drop(tx);
        app.advice.take().unwrap().join().unwrap();

        app.pending = false;
        assert_job_finishes(&mut app, "read _; echo 'Updated.'", "Updated.");
        assert_job_finishes(&mut app, "read _; exit 1", "Update failed");
    }
}
