mod input;
mod options;
mod view;
use super::{theme, widgets, window};
use crate::{
    domain::questions::reminder,
    external::questions::{Document, FEED_ERROR},
};
use crossterm::{
    event::{Event, KeyCode as Key, KeyEvent, KeyModifiers},
    execute, terminal,
};
use ratatui::{Frame, layout::Rect, text::Text};
use std::{
    io::{self, IsTerminal},
    path::Path,
    process::{Child, ExitCode},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tui_input::Input;

enum Mode {
    Browse,
    Picker,
    Answer(Input),
    Duration(Input),
    Pending(Child),
    Sent,
    Exit,
}

#[derive(Default)]
struct Render {
    failed: bool,
    cache: Vec<(u16, Text<'static>)>,
    scroll: u16,
    limit: u16,
    hits: Vec<(Rect, char)>,
    close: Rect,
}
struct App {
    stop: Arc<AtomicBool>,
    doc: Document,
    mode: Mode,
    status: String,
    view: Render,
}
impl App {
    fn new(path: &Path) -> io::Result<Self> {
        Ok(Self {
            doc: Document::read(path)?,
            stop: Arc::default(),
            mode: Mode::Browse,
            status: String::new(),
            view: Render::default(),
        })
    }
    fn poll(&mut self) -> io::Result<bool> {
        let Mode::Pending(child) = &mut self.mode else {
            return Ok(false);
        };
        let Some(status) = child.try_wait()? else {
            return Ok(false);
        };
        if status.success() {
            self.mode = Mode::Exit;
            return Ok(true);
        }
        self.mode = Mode::Browse;
        self.status = match status.code() {
            Some(n) if n == i32::from(FEED_ERROR) => {
                "The feed is not writable; nothing changed.".into()
            }
            _ => {
                let code = status
                    .code()
                    .map_or_else(|| status.to_string(), |n| n.to_string());
                format!("Closing the pane failed (exit {code}); the question is still open.")
            }
        };
        Ok(true)
    }
    fn refresh(&mut self) -> bool {
        if !matches!(self.mode, Mode::Browse) {
            return false;
        }
        match self.doc.refresh() {
            Ok(false) => false,
            Ok(true) => {
                self.view.cache.clear();
                self.view.scroll = 0;
                self.status = "The question changed. Check the choices before answering.".into();
                true
            }
            Err(e) => {
                self.status = e.to_string();
                true
            }
        }
    }
    fn drive(&mut self) -> io::Result<ExitCode> {
        let _lease = self.doc.lease()?;
        self.stop = window::signals()?;
        let parent = rustix::process::getppid();
        let (mut guard, mut term) = window::Screen::enter()?;
        execute!(io::stdout(), terminal::BeginSynchronizedUpdate)?;
        window::draw(&mut term, |f| self.draw(f))?;
        execute!(io::stdout(), terminal::EndSynchronizedUpdate)?;
        let mut last = std::time::Instant::now();
        while !self.stop.load(Ordering::Relaxed) {
            if parent != rustix::process::getppid() || !window::connected() {
                break;
            }
            let input = guard.0.next()?;
            let mut changed = guard.0.take_theme_changed();
            if let Some(event) = &input {
                self.event(event);
            }
            changed |= self.poll()?;
            if last.elapsed() >= Duration::from_secs(1) {
                changed |= self.refresh();
                last = std::time::Instant::now();
            }
            if !changed && input.is_none() {
                continue;
            }
            if matches!(self.mode, Mode::Exit) {
                return Ok(ExitCode::SUCCESS);
            }
            window::draw(&mut term, |f| self.draw(f))?;
        }
        Ok(ExitCode::from(TERMINATED))
    }
}
const TERMINATED: u8 = 143;
pub(crate) fn run(path: &Path) -> ExitCode {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        eprintln!("question popup requires a terminal");
        return ExitCode::FAILURE;
    }
    match App::new(path) {
        Ok(mut app) => app.drive().unwrap_or_else(|e| {
            eprintln!("question-pane: {e}");
            ExitCode::from(TERMINATED)
        }),
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod click_tests;
#[cfg(test)]
mod tests;
