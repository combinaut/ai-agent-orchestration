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
fn should_wake(event: &notify::Result<Event>) -> bool {
    event.as_ref().map_or(true, relevant)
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
        sync::{atomic::AtomicUsize, mpsc},
        time::{Duration, Instant},
    };

    fn ready_feed(dir: &Path, deadline: Instant) -> (Feed, mpsc::Receiver<()>) {
        let (signal, ready) = mpsc::sync_channel(1);
        let accepts = move |result: &notify::Result<Event>| {
            let Ok(event) = result else {
                return false;
            };
            if event.paths.iter().any(|path| path.ends_with("probe")) {
                let _ = signal.try_send(());
            }
            relevant(event) && !event.need_rescan() && !matches!(event.kind, EventKind::Remove(_))
        };
        let (wake, reader) = mpsc::sync_channel(1);
        let feed = Feed::watch(dir, Config::default(), accepts, move || {
            let _ = wake.try_send(());
        })
        .unwrap();
        loop {
            assert!(
                Instant::now() < deadline,
                "native feed did not become ready"
            );
            std::fs::write(dir.join("probe"), "ready").unwrap();
            if ready.recv_timeout(Duration::from_millis(100)).is_ok() {
                return (feed, reader);
            }
        }
    }

    #[test]
    fn native_feed_wakes_reader_on_log_creation() {
        let dir = tempfile::tempdir().unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let (feed, reader) = ready_feed(dir.path(), deadline);
        let log = dir.path().join("coordinator-feed.log");
        while Instant::now() < deadline {
            std::fs::write(&log, "action").unwrap();
            let remaining = deadline.saturating_duration_since(Instant::now());
            if reader
                .recv_timeout(remaining.min(Duration::from_secs(1)))
                .is_ok()
            {
                assert!(feed.changed());
                return;
            }
            std::fs::remove_file(&log).unwrap();
        }
        panic!("native feed did not signal log creation");
    }

    #[test]
    fn events_wake_reader_before_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("coordinator-feed.log");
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
        assert!(relevant(&event.add_path("coordinator-feed.log".into())));
    }
}
