use super::{App, DefaultTerminal, Error, Stage, rows, startup, window};
use crate::{
    domain::setup::Facts,
    external::{
        doctor::{DoneCheck, DoneState, DoneTask, Probes, verify_done},
        setup::chrome,
    },
};
use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    task::Poll,
    thread,
    time::Instant,
};

enum Update {
    Check(usize, DoneCheck),
    Chrome(Option<String>),
}

struct Verification {
    tasks: Vec<DoneTask>,
    results: Vec<Option<DoneCheck>>,
    started: Instant,
}

impl Verification {
    fn new(app: &App, facts: &Facts) -> Self {
        let tasks = DoneTask::for_setup(facts.settings.herdr && !facts.links_only, &app.form);
        Self {
            results: vec![None; tasks.len()],
            tasks,
            started: Instant::now(),
        }
    }

    fn rows(&self) -> Vec<String> {
        let frames = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
        let frame = (self.started.elapsed().as_millis() / 100) % frames.len() as u128;
        let active = self.results.iter().position(Option::is_none).map_or_else(
            || "Checking Chrome extension".into(),
            |i| self.tasks[i].label(),
        );
        let mut rows = vec![
            format!("{} {active}", frames[frame as usize]),
            String::new(),
        ];
        rows.extend(DoneCheck::installed().rows());
        rows.extend(self.results.iter().flatten().flat_map(DoneCheck::rows));
        rows
    }

    fn signed_in(&self, id: &str) -> bool {
        self.completed().any(|(task, check)| {
            matches!(task, DoneTask::Tool(i) if super::TOOLS[i].id == id)
                && check.state == DoneState::Ok
        })
    }

    fn completed(&self) -> impl Iterator<Item = (DoneTask, &DoneCheck)> {
        self.tasks
            .iter()
            .copied()
            .zip(&self.results)
            .filter_map(|(task, result)| Some((task, result.as_ref()?)))
    }

    fn show_done(&self, app: &mut App, facts: &Facts, mut notes: Vec<String>) {
        let gh_ok = self
            .completed()
            .any(|(task, check)| task == DoneTask::Github && check.state != DoneState::Pending);
        let mut checks = app.form.install_checks();
        checks.extend(
            self.completed()
                .filter(|(task, check)| {
                    !matches!(task, DoneTask::Tool(_)) || check.state != DoneState::Pending
                })
                .map(|(_, check)| check.clone()),
        );
        app.logins = rows::missing_logins(&app.form, |id| self.signed_in(id), gh_ok);
        app.finish = rows::done_rows(&checks, &app.logins, facts.integration.font.is_some());
        app.finish.splice(1..1, app.backup.clone());
        if startup::gemini_enabled(&app.form)
            && !crate::external::agents::gemini::onboarding_complete(&facts.layout.home)
        {
            app.finish
                .push("Enter also opens Antigravity's first-run terms and privacy choices.".into());
            app.logins.retain(|step| step.program != "agy");
        }
        for step in &app.logins {
            let args = step.args.join(" ");
            notes.push(format!("Sign in with {} {args}", step.program));
        }
        app.finish.extend(notes);
        app.visit(Stage::Done);
    }
}
pub(super) fn finish(
    app: &mut App,
    facts: &Facts,
    mut notes: Vec<String>,
    service_errors: Option<String>,
    term: &mut DefaultTerminal,
    stop: &AtomicBool,
    input: &mut window::Input,
) -> Result<(), Error> {
    app.visit(Stage::Verify);
    let mut checks = Verification::new(app, facts);
    app.progress = checks.rows();
    term.draw(|f| app.draw(f))?;
    let chrome = run_checks(app, &mut checks, facts, term, stop, input)?;
    if app.stage == Stage::Exit {
        app.report_completion(notes, service_errors);
        return Ok(());
    }
    notes.extend(chrome);
    checks.show_done(app, facts, notes);
    if let Some(text) = service_errors {
        app.finish[0] = "Setup finished with watcher service errors".into();
        app.finish.insert(
            2,
            "Set watchers.service = false to run without services.".into(),
        );
        app.finish.extend(text.lines().map(str::to_owned));
    }
    Ok(())
}
fn run_checks(
    app: &mut App,
    checks: &mut Verification,
    facts: &Facts,
    term: &mut DefaultTerminal,
    stop: &AtomicBool,
    input: &mut window::Input,
) -> Result<Option<String>, Error> {
    let probes = Probes::default();
    let tasks = checks.tasks.clone();
    let (send, recv) = sync_channel(tasks.len() + 1);
    thread::scope(|scope| {
        let active = probes.clone();
        scope.spawn(move || publish(facts, &tasks, &active, &send));
        let result = wait(app, checks, &recv, term, stop, input);
        probes.close();
        result
    })
}
fn publish(facts: &Facts, tasks: &[DoneTask], probes: &Probes, send: &SyncSender<Update>) {
    verify_done(probes.clone(), tasks, |i, check| {
        let _ = send.send(Update::Check(i, check));
    });
    let _ = send.send(Update::Chrome(chrome::guide_with_probes(facts, probes)));
}
fn wait(
    app: &mut App,
    checks: &mut Verification,
    recv: &Receiver<Update>,
    term: &mut DefaultTerminal,
    stop: &AtomicBool,
    input: &mut window::Input,
) -> Result<Option<String>, Error> {
    let parent = rustix::process::getppid();
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if parent != rustix::process::getppid() || !window::connected() {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        if let Some(event) = input.next()? {
            app.event(&event);
        }
        if app.stage == Stage::Exit {
            return Ok(None);
        }
        if let Poll::Ready(chrome) = drain(checks, recv)? {
            return Ok(chrome);
        }
        app.progress = checks.rows();
        term.draw(|f| app.draw(f))?;
    }
}
fn drain(checks: &mut Verification, recv: &Receiver<Update>) -> io::Result<Poll<Option<String>>> {
    loop {
        match recv.try_recv() {
            Ok(Update::Check(i, check)) => checks.results[i] = Some(check),
            Ok(Update::Chrome(chrome)) => return Ok(Poll::Ready(chrome)),
            Err(TryRecvError::Empty) => return Ok(Poll::Pending),
            Err(TryRecvError::Disconnected) => {
                return Err(io::Error::other("Setup checks stopped"));
            }
        }
    }
}

#[cfg(test)]
mod tests;
