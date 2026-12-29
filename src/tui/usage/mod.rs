mod details;
mod input;
mod limits;
mod pace;
mod screen;
use super::window::{self, Panel};
use crate::{
    Provider, UsageSnapshot,
    external::usage::{self, Worker},
    paths::Paths,
};
use crossterm::event::Event;
use ratatui::Frame;
use std::{
    io,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const PERIOD: Duration = Duration::from_secs(30);
struct Update {
    snapshot: UsageSnapshot,
    workers: Option<Vec<Worker>>,
}
struct Appearance {
    icons: bool,
    color: bool,
}
struct App {
    paths: Arc<Paths>,
    data: Update,
    providers: Vec<Provider>,
    tab: usize,
    scroll: usize,
    pending: Option<JoinHandle<io::Result<Update>>>,
    stop: Arc<AtomicBool>,
    next: Instant,
    auto: bool,
    gemini: bool,
    first: bool,
    appearance: Appearance,
    page: usize,
    close: ratatui::layout::Rect,
    error: String,
}

impl App {
    fn new(paths: Paths, auto: bool, providers: Vec<Provider>) -> Self {
        let snapshot = UsageSnapshot::load_for(&paths.claude, &providers);
        Self {
            page: 0,
            close: ratatui::layout::Rect::default(),
            error: String::new(),
            appearance: Appearance {
                icons: usage::icons(&paths),
                color: std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty()),
            },
            paths: Arc::new(paths),
            data: Update {
                snapshot,
                workers: None,
            },
            providers,
            tab: 0,
            scroll: 0,
            pending: None,
            stop: Arc::default(),
            next: Instant::now(),
            auto,
            gemini: false,
            first: true,
        }
    }

    fn refresh(&mut self, force: bool) {
        if self.pending.is_some() {
            return;
        }
        self.set_providers(usage::providers());
        let providers = self.providers.clone();
        let paths = self.paths.clone();
        let stop = self.stop.clone();
        let mut snapshot = self.data.snapshot.clone();
        self.next = Instant::now() + PERIOD;
        self.gemini = providers.contains(&Provider::Gemini)
            && (force || UsageSnapshot::gemini_due(&paths.claude));
        self.pending = thread::Builder::new()
            .spawn(move || {
                let deadline = Instant::now() + PERIOD;
                let cancelled = || stop.load(Ordering::Relaxed) || Instant::now() >= deadline;
                snapshot.collect_for(&paths.claude, &providers, force, &cancelled)?;
                let workers = usage::workers(&paths.claude, &providers, &cancelled);
                Ok(Update { snapshot, workers })
            })
            .ok();
        if self.pending.is_none() {
            self.first = false;
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(job) = self.pending.take() {
            let _ = job.join();
        }
    }
}

impl Panel for App {
    fn ready(&mut self) -> io::Result<bool> {
        self.refresh(false);
        Ok(true)
    }
    fn tick(&mut self) -> bool {
        if self.pending.as_ref().is_some_and(JoinHandle::is_finished) {
            match self.pending.take().and_then(|j| j.join().ok()) {
                Some(Ok(data)) => {
                    self.data = data;
                    self.error.clear();
                }
                Some(Err(e)) => self.error = format!("Refresh failed: {e}"),
                None => self.error = "Refresh failed: collector stopped".into(),
            }
            self.first = false;
            if Instant::now() >= self.next {
                self.next = Instant::now() + PERIOD;
            }
        }
        if self.auto && Instant::now() >= self.next {
            self.refresh(false);
        }
        false
    }
    fn event(&mut self, event: &Event) -> bool {
        self.input(event)
    }
    fn draw(&mut self, frame: &mut Frame) {
        self.paint(frame);
    }
}

pub(crate) fn run() -> io::Result<ExitCode> {
    let paths = Paths::from_env().map_err(io::Error::other)?;
    let mut app = App::new(paths, usage::auto_refresh(), usage::providers());
    let deadline = Instant::now() + Duration::from_millis(500);
    app.data.workers = usage::workers(&app.paths.claude, &app.providers, &|| {
        Instant::now() >= deadline
    });
    window::show(Some("usage"), &mut app)
}

#[cfg(test)]
mod tests;
