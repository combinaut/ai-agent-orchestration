#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
enum Stage {
    #[default]
    Waiting,
    Registered,
    Signed,
}
#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::external::remote) struct Progress {
    pub(in crate::external::remote) page: bool,
    pub(in crate::external::remote) wrong: bool,
    stage: Stage,
}

impl Progress {
    pub(super) fn register(&mut self) {
        self.stage = Stage::Registered;
    }
    pub(super) fn sign_in(&mut self) {
        if self.passkey() {
            self.stage = Stage::Signed;
        }
    }
    pub(in crate::external::remote) fn signed(self) -> bool {
        matches!(self.stage, Stage::Signed)
    }
    pub(in crate::external::remote) fn passkey(self) -> bool {
        !matches!(self.stage, Stage::Waiting)
    }
}

impl super::App {
    pub(in crate::external::remote) fn clear_progress(&self) {
        if let Ok(mut p) = self.progress.lock() {
            *p = Progress::default();
        }
    }
    pub(in crate::external::remote) fn progress(&self) -> Progress {
        self.progress
            .lock()
            .map_or_else(|_| Progress::default(), |p| *p)
    }
}
