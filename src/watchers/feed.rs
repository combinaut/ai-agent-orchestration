use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

const LOG: &str = "coordinator-feed.log";

pub(super) struct Feed<W = RecommendedWatcher> {
    watcher: W,
    log: PathBuf,
    present: Cell<bool>,
    pending: Arc<AtomicBool>,
}
impl Feed {
    pub(super) fn attach(dir: &Path) -> notify::Result<Self> {
        let reader = thread::current();
        Self::watch(dir, Config::default(), should_wake, move || reader.unpark())
    }
}
impl<W: Watcher> Feed<W> {
    fn watch(
        dir: &Path,
        config: Config,
        accepts: impl Fn(&notify::Result<Event>) -> bool + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> notify::Result<Self> {
        let pending = Arc::new(AtomicBool::new(false));
        let flag = pending.clone();
        let handler = move |event: notify::Result<Event>| {
            if accepts(&event) && !flag.swap(true, Ordering::Release) {
                wake();
            }
        };
        let log = dir.join(LOG);
        let mut feed = Self {
            present: Cell::new(log.exists()),
            log,
            watcher: W::new(handler, config)?,
            pending,
        };
        feed.watcher.watch(dir, RecursiveMode::NonRecursive)?;
        Ok(feed)
    }
    pub(super) fn changed(&self) -> bool {
        let present = self.log.exists();
        let was_present = self.present.replace(present);
        let created = present && !was_present;
        self.pending.swap(false, Ordering::Acquire) || created
    }
}
fn should_wake(event: &notify::Result<Event>) -> bool {
    event.as_ref().map_or(true, relevant)
}

fn relevant(event: &Event) -> bool {
    event.need_rescan()
        || (!matches!(event.kind, EventKind::Access(_))
            && event.paths.iter().any(|path| path.ends_with(LOG)))
}
#[cfg(test)]
mod tests {
    use super::*;
    use notify::PollWatcher;
    use std::{
        sync::atomic::AtomicUsize,
        time::{Duration, Instant},
    };

    #[test]
    fn native_feed_wakes_reader_on_log_creation() {
        let dir = tempfile::tempdir().unwrap();
        let feed = Feed::attach(dir.path()).unwrap();
        std::fs::write(dir.path().join(LOG), "action").unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !feed.changed() {
            assert!(Instant::now() < deadline, "reader missed log creation");
            thread::park_timeout(Duration::from_millis(200));
        }
    }

    #[test]
    fn creation_without_callback_signals_once() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join(LOG);
        let config = Config::default().with_manual_polling();
        let feed = Feed::<PollWatcher>::watch(dir.path(), config, should_wake, || {}).unwrap();
        assert!(!feed.changed());
        std::fs::write(&log, "action").unwrap();
        assert!(feed.changed());
        assert!(!feed.changed());
        std::fs::remove_file(&log).unwrap();
        assert!(!feed.changed());
        std::fs::write(&log, "next").unwrap();
        assert!(feed.changed());
    }

    #[test]
    fn events_wake_reader_before_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join(LOG);
        let wakes = Arc::new(AtomicUsize::new(0));
        let count = wakes.clone();
        let config = Config::default().with_manual_polling();
        let feed = Feed::<PollWatcher>::watch(dir.path(), config, should_wake, move || {
            count.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();

        std::fs::write(&log, "action").unwrap();
        feed.watcher.poll_blocking().unwrap();
        assert_eq!(wakes.load(Ordering::Relaxed), 1);
        std::fs::remove_file(&log).unwrap();
        feed.watcher.poll_blocking().unwrap();
        assert_eq!(wakes.load(Ordering::Relaxed), 1);
        assert!(feed.changed());
        assert!(!feed.changed());

        std::fs::write(&log, "next").unwrap();
        feed.watcher.poll_blocking().unwrap();
        assert_eq!(wakes.load(Ordering::Relaxed), 2);
        assert!(feed.changed());
    }
    #[test]
    fn monitor_updates_do_not_wake_reader() {
        let event = Event::new(EventKind::Any).add_path("coordinator-feed.monitor".into());
        assert!(!relevant(&event));
        assert!(relevant(&event.add_path(LOG.into())));
    }
}
