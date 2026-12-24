use super::{Hooks, Value, array, commands};

impl Hooks {
    pub(super) fn owns_status(&self, doc: &Value) -> bool {
        let Some(recorded) = &self.status else {
            return false;
        };
        let current = &doc["statusLine"];
        if recorded == current {
            return true;
        }
        let old =
            serde_json::json!({"type":"command","command":crate::domain::statusline::COMMAND});
        let mut timed = old.clone();
        timed["refreshInterval"] = serde_json::json!(crate::domain::statusline::REFRESH_SECONDS);
        (recorded == &old && current == &timed) || (recorded == &timed && current == &old)
    }

    pub(super) fn report_changes(&self, doc: &Value, kept: &mut Vec<String>) {
        let path = self.path.display();
        for cmd in &self.commands {
            if !commands(doc).any(|v| v == cmd) {
                kept.push(format!(
                    "hook settings in {path} because {} changed or was removed.",
                    cmd["command"]
                ));
            }
        }
        for rule in &self.allow {
            if !array(&doc["permissions"]["allow"]).any(|v| v == rule) {
                kept.push(format!(
                    "permissions in {path} because {rule} changed or was removed."
                ));
            }
        }
        if self.status.is_some() && !self.owns_status(doc) {
            kept.push(format!(
                "status line in {path} because it changed or was removed."
            ));
        }
    }
}

impl super::Record {
    pub(in crate::external::setup::uninstall) fn recover_hooks(
        &mut self,
    ) -> Result<(), super::Error> {
        if let Some((hash, prior)) = self.prior_hooks.take()
            && super::regular(&prior.path)
            && super::super::digest(&prior.path)? == hash
        {
            self.hooks = Some(prior);
        }
        Ok(())
    }
}
