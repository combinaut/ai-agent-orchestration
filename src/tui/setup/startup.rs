use super::{App, Error, Form};
use crate::external::{
    doctor::{DoneCheck, DoneState},
    setup::start,
};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Stopped,
    Finished,
    Start,
}

pub(super) fn stopped(error: Option<&std::io::Error>) -> std::process::ExitCode {
    if let Some(notice) = error.and_then(std::io::Error::get_ref) {
        eprintln!("{notice}");
    }
    eprintln!("Setup stopped. Run the same line again to go on.");
    std::process::ExitCode::FAILURE
}

impl App {
    pub(super) fn finish_notes(
        &mut self,
        checks: &[DoneCheck],
        mut notes: Vec<String>,
        errors: Option<String>,
    ) {
        self.finish
            .extend(notes.iter().flat_map(|s| s.lines().map(str::to_owned)));
        notes.extend(
            checks
                .iter()
                .filter(|c| c.state == DoneState::Failed)
                .flat_map(DoneCheck::rows),
        );
        if let Some(text) = &errors {
            self.finish[0] = "Setup finished with watcher service errors".into();
            self.finish.insert(
                2,
                "Set watchers.service = false to run without services.".into(),
            );
            self.finish.extend(text.lines().map(str::to_owned));
        }
        if !notes.is_empty() || errors.is_some() {
            self.report_completion(notes, errors);
        }
    }

    pub(super) fn report_completion(&mut self, notes: Vec<String>, errors: Option<String>) {
        let mut lines = vec!["Setup finished.".to_owned()];
        lines.extend(self.backup.clone());
        lines.extend(
            self.notes
                .iter()
                .filter(|n| !n.is_empty())
                .map(ToString::to_string),
        );
        lines.extend(notes);
        if let Some(errors) = errors {
            lines.push(errors);
            lines.push("Set watchers.service = false to run without services.".into());
        }
        self.completion = Some(lines.join("\n"));
    }

    pub(super) fn print_completion(&self) {
        if let Some(text) = &self.completion {
            println!("{text}");
            if self.outcome == Outcome::Finished {
                println!("Run orch start.");
            }
        }
    }
}

type Step = (&'static str, &'static str, &'static [&'static str]);

pub(super) fn run(app: &App, home: &Path) -> Result<(), Error> {
    start_after_setup(
        app,
        || start::gemini_onboarding(home),
        start::run_logins,
        start::start,
    )
}

fn start_after_setup(
    app: &App,
    onboard: impl FnOnce() -> Result<bool, Error>,
    logins: impl FnOnce(&[Step]) -> Result<(), Error>,
    launch: impl FnOnce() -> Result<(), Error>,
) -> Result<(), Error> {
    let skip_gemini = gemini_enabled(&app.form) && !onboard()?;
    if skip_gemini {
        eprintln!("Gemini sign-in skipped. Run orch setup to review Antigravity's terms.");
    }
    let steps: Vec<_> = app
        .logins
        .iter()
        .filter(|login| !skip_gemini || login.program != "agy")
        .map(|login| (login.label, login.program, login.args))
        .collect();
    logins(&steps)?;
    launch()
}

pub(super) fn gemini_enabled(form: &Form) -> bool {
    form.available().any(|(_, tool)| tool.id == "gemini")
}

#[cfg(test)]
#[test]
fn declined_gemini_consent_still_starts_the_coordinator() {
    use super::{rows, tests::configured_wizard};
    let mut app = configured_wizard("providers.enabled=['claude','gemini']", false);
    app.form.detected.found[2] = true;
    app.logins = rows::missing_logins(&app.form, |_| false, true);
    let started = std::cell::Cell::new(false);
    start_after_setup(
        &app,
        || Ok(false),
        |logins| {
            assert_eq!(logins, [("Claude", "claude", &["auth", "login"][..])]);
            Ok(())
        },
        || {
            started.set(true);
            Ok(())
        },
    )
    .unwrap();
    assert!(started.get());
}

impl App {
    pub(super) fn interrupted(&mut self, event: &super::Event) -> bool {
        if matches!(event, super::Event::Key(k) if k.code == super::Key::Char('c') && k.modifiers.contains(super::KeyModifiers::CONTROL))
        {
            if matches!(self.stage, super::Stage::Verify | super::Stage::Done) {
                self.outcome = Outcome::Finished;
            }
            self.visit(super::Stage::Exit);
            return true;
        }
        if self.stage == super::Stage::Install {
            if matches!(event, super::Event::Key(k) if k.code == super::Key::Esc) {
                self.visit(super::Stage::Exit);
            }
            return true;
        }
        false
    }
}

pub(super) fn prepare(session: &super::Session) -> Result<App, Error> {
    use super::{detect, plan};
    let first = session.facts.manifest.is_none();
    let form = Form::new(&session.config, detect(&session.facts), first)?;
    let mut app = App::new(
        form,
        &crate::domain::setup::plan(&session.facts),
        plan::linked(&session.facts),
    );
    app.configure(session);
    Ok(app)
}

pub(super) fn poll(
    app: &mut App,
    term: &mut super::DefaultTerminal,
    input: &mut super::window::Input,
) -> super::io::Result<Option<super::Event>> {
    let event = input.next()?;
    if event.is_none() && input.take_theme_changed() {
        term.draw(|f| app.draw(f))?;
    }
    Ok(event)
}
