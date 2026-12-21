use super::{App, Job, JoinHandle, Mode, Request, io};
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
            self.text =
                "Getting release... done\nInstalling... done\nUpdating tools... done\nUpdated."
                    .into();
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
                self.text = "Updating...".into();
            }
            Err(e) => self.text = e.to_string(),
        }
    }

    pub(in crate::tui) fn poll(&mut self) -> bool {
        if let Some(job) = &mut self.job {
            let (text, done) = job.poll().unwrap_or_else(|e| (e.to_string(), true));
            if done {
                self.job = None;
            }
            if text.is_empty() || text == self.text {
                return false;
            }
            self.text = text;
            return true;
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
}
