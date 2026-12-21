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
    fn monitor_updates_do_not_wake_reader() {
        let event = Event::new(EventKind::Any).add_path("coordinator-feed.monitor".into());
        assert!(!relevant(&event));
        assert!(relevant(&event.add_path("coordinator-feed.log".into())));
    }
}
