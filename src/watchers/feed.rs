use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

pub(super) struct Feed<W = RecommendedWatcher> {
    watcher: W,
    pending: Arc<AtomicBool>,
}
impl Feed {
    pub(super) fn attach(dir: &Path) -> notify::Result<Self> {
        let reader = thread::current();
        Self::watch(dir, Config::default(), move || reader.unpark())
    }
}
impl<W: Watcher> Feed<W> {
    fn watch(dir: &Path, config: Config, wake: impl Fn() + Send + 'static) -> notify::Result<Self> {
        let pending = Arc::new(AtomicBool::new(false));
        let flag = pending.clone();
        let handler = move |event: notify::Result<Event>| {
            if event.as_ref().map_or(true, relevant) && !flag.swap(true, Ordering::Release) {
                wake();
            }
        };
        let mut feed = Self {
            watcher: W::new(handler, config)?,
            pending,
        };
        feed.watcher.watch(dir, RecursiveMode::NonRecursive)?;
        Ok(feed)
    }
    pub(super) fn changed(&self) -> bool {
        self.pending.swap(false, Ordering::Acquire)
    }
}
fn relevant(event: &Event) -> bool {
    event.need_rescan()
        || (!matches!(event.kind, EventKind::Access(_))
            && event
                .paths
                .iter()
                .any(|path| path.ends_with("coordinator-feed.log")))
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
        std::fs::write(dir.path().join("coordinator-feed.log"), "action").unwrap();

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "native feed did not signal log creation"
            );
            if feed.changed() {
                break;
            }
            thread::park_timeout(remaining);
        }
    }

    #[test]
    fn events_wake_reader_before_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("coordinator-feed.log");
        let wakes = Arc::new(AtomicUsize::new(0));
        let count = wakes.clone();
        let config = Config::default().with_manual_polling();
        let feed = Feed::<PollWatcher>::watch(dir.path(), config, move || {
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
        assert!(relevant(&event.add_path("coordinator-feed.log".into())));
    }
}
