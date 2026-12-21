use std::sync::{Condvar, Mutex};

static ACTIVE: Mutex<usize> = Mutex::new(0);
static AVAILABLE: Condvar = Condvar::new();

pub(super) struct Home(tempfile::TempDir);

impl Home {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut active = AVAILABLE.wait_while(ACTIVE.lock().unwrap(), |n| *n >= 4).unwrap();
        *active += 1;
        Self(dir)
    }
    pub(super) fn path(&self) -> &std::path::Path {
        self.0.path()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        *ACTIVE.lock().unwrap() -= 1;
        AVAILABLE.notify_one();
    }
}
