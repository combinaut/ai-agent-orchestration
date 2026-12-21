use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

pub(super) struct Feed {
    _watcher: RecommendedWatcher,
    pending: Arc<AtomicBool>,
}
impl Feed {
    pub(super) fn attach(dir: &Path) -> notify::Result<Self> {
        let pending = Arc::new(AtomicBool::new(false));
        let wake = pending.clone();
        let reader = thread::current();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            if event.as_ref().map_or(true, relevant) && !wake.swap(true, Ordering::Release) {
                reader.unpark();
            }
        })?;
        watcher.watch(dir, RecursiveMode::NonRecursive)?;
        Ok(Self {
            _watcher: watcher,
            pending,
        })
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
    #[test]
    fn events_wake_reader_before_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let feed = Feed::attach(dir.path()).unwrap();
        std::fs::write(dir.path().join("coordinator-feed.log"), "action").unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !feed.changed() {
            let left = end.saturating_duration_since(std::time::Instant::now());
            assert!(!left.is_zero());
            thread::park_timeout(left);
        }
    }
    #[test]
    fn monitor_updates_do_not_wake_reader() {
        let event = Event::new(EventKind::Any).add_path("coordinator-feed.monitor".into());
        assert!(!relevant(&event));
        assert!(relevant(&event.add_path("coordinator-feed.log".into())));
    }
}
