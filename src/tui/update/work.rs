use super::{App, DemoJob, Document, Job, JoinHandle, Mode, Request, io};

impl App {
    pub(in crate::tui) fn apply(&mut self) {
        if !self.valid() {
            return;
        }
        let Some(tag) = self.tag.clone() else { return };
        if self.advice.is_some() {
            self.pending = true;
            return;
        }
        self.pending = false;
        self.picker = super::Picker::Closed;
        self.scroll = 0;
        self.tag = None;
        self.finished = true;
        if self.mode == Mode::Demo {
            self.apply_demo();
            return;
        }
        let request = Request {
            tag,
            identity: self.id.clone(),
            tools: (self.mode == Mode::Popup).then(|| std::mem::take(&mut self.commands)),
        };
        match Job::start(&request) {
            Ok(job) => {
                self.job = Some(job);
                self.doc = Document::message("Updating...");
            }
            Err(e) => self.doc = Document::message(e.to_string()),
        }
    }

    fn apply_demo(&mut self) {
        if let Some(duration) = self.demo_slow {
            self.demo_job = Some(DemoJob::start(duration));
            self.doc = Document::message("Getting and verifying the release...");
            return;
        }
        self.doc = Document::message(
            "Getting release... done\nInstalling... done\nUpdating tools... done\nUpdated.",
        );
    }

    pub(in crate::tui) fn poll(&mut self) -> bool {
        if let Some(changed) = self.poll_job() {
            return changed;
        }
        if self.finished || self.id.is_empty() {
            return false;
        }
        if !self.valid() {
            return true;
        }
        if self.check.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(job) = self.check.take()
        {
            self.checked(
                job.join()
                    .unwrap_or_else(|_| Err(io::Error::other("Check failed"))),
            );
            return true;
        }
        if self.advice.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(job) = self.advice.take()
        {
            self.advised(job.join().unwrap_or_default());
            return true;
        }
        false
    }

    fn poll_job(&mut self) -> Option<bool> {
        if let Some(job) = &self.demo_job {
            let (text, done) = job.poll();
            if done {
                self.demo_job = None;
            }
            if !self.doc.is_same_message(text) {
                self.doc = Document::message(text);
                return Some(true);
            }
            return Some(done);
        }
        let job = self.job.as_mut()?;
        let (text, done) = job.poll().unwrap_or_else(|e| (e.to_string(), true));
        if done {
            self.job = None;
        }
        if !text.is_empty() && !self.doc.is_same_message(&text) {
            self.doc = Document::message(text);
            return Some(true);
        }
        Some(done)
    }

    pub(super) fn valid(&mut self) -> bool {
        if self.finished || self.mode == Mode::Demo || self.id.is_empty() {
            return true;
        }
        if super::update::identity().is_ok_and(|id| id == self.id) {
            return true;
        }
        self.finished = true;
        self.probes.close();
        self.advice = None;
        self.check = None;
        self.tag = None;
        self.pending = false;
        self.picker = super::Picker::Closed;
        self.doc =
            Document::message("The installation or settings changed. Close and reopen this popup.");
        false
    }
}
