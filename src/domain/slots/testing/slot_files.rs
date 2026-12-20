use std::fs;
use std::path::{Path, PathBuf};

use super::{OWN, World};
use crate::domain::slots::Clock;

impl World {
    pub(crate) fn after_publish(&mut self, action: fn(&Path)) {
        self.files.after_publish = Some(action);
    }

    pub(crate) fn fail_publish(&self) {
        fs::create_dir(self.path(&format!(".slot.{}", std::process::id()))).unwrap();
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub(crate) fn add_slot(&self, name: &str, content: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        fs::File::open(path)
            .unwrap()
            .set_modified(self.now())
            .unwrap();
    }

    pub(crate) fn add_link(&self, name: &str, content: &str) {
        let target = format!(".{name}");
        self.add_slot(&target, content);
        std::os::unix::fs::symlink(target, self.path(name)).unwrap();
    }

    pub(crate) fn remove_slot(&self, name: &str) {
        fs::remove_file(self.path(name)).unwrap();
    }

    pub(crate) fn slot_names(&self) -> Vec<String> {
        self.files
            .entries()
            .unwrap()
            .into_iter()
            .map(|it| it.name.into_string().unwrap())
            .collect()
    }

    pub(crate) fn slot(&self, name: &str) -> Option<String> {
        Some(fs::read_to_string(self.path(name)).ok()?.trim_end().into())
    }

    pub(crate) fn set_note(&self, name: &str, note: &str) {
        self.add_slot(&format!(".notes/{name}"), note);
    }
    pub(crate) fn note(&self, name: &str) -> Option<String> {
        self.slot(&format!(".notes/{name}"))
    }
    pub(crate) fn set_saved_start(&self, name: &str, pid: &str, start: &str) {
        self.add_slot(&format!(".ids/{name}"), &format!("{pid} {start}"));
    }
    pub(crate) fn start_of(&self, name: &str) -> Option<String> {
        Some(self.files.saved_start(&name.parse().unwrap())?.start)
    }

    pub(crate) fn events(&self) -> Vec<String> {
        self.slot(".events")
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn hold_lock(&self) {
        self.add_slot(".lock/pid", &OWN.to_string());
        self.add_process(OWN);
    }
    pub(crate) fn free_lock(&self) {
        fs::remove_dir_all(self.path(".lock")).unwrap();
    }
    pub(crate) fn is_locked(&self) -> bool {
        self.path(".lock").exists()
    }
}
