use super::{Options, Outcome, fail, git_text};
use crate::external::settings;
impl Options {
    pub(super) fn validate(&self) -> Outcome<()> {
        if self.concurrency == 0 || self.agent_timeout == 0 || self.timeout == 0 {
            return Err(fail(
                "--concurrency, --agent-timeout and --timeout must be at least 1",
            ));
        }
        if self.concurrency > 8 {
            return Err(fail("--concurrency must be at most 8"));
        }
        if !(1..=50).contains(&self.max_slices) {
            return Err(fail("--max-slices must be from 1 to 50"));
        }
        let head = git_text(&["rev-parse", "HEAD"]).map_err(fail)?;
        if head.trim() != self.head {
            return Err(fail(format!("HEAD is {}, not {}", head.trim(), self.head)));
        }
        let dirty = git_text(&["status", "--porcelain", "--untracked-files=all"]).map_err(fail)?;
        if let Some(line) = dirty.lines().next() {
            return Err(fail(format!("the tree is not clean; commit first: {line}")));
        }
        Ok(())
    }
    pub(super) fn models(&self) -> Outcome<(String, String)> {
        let v = settings::values().map_err(fail)?;
        let default = if v["ORCH_PROVIDERS"].split(',').any(|p| p == "codex") {
            "codex"
        } else {
            "claude"
        };
        let runtime = self.runtime.clone().unwrap_or_else(|| default.into());
        if let Some(model) = &self.model {
            return Ok((runtime, model.clone()));
        }
        if runtime == "claude" {
            let tiers = v["ORCH_CLAUDE_TIERS"]
                .split(',')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            let name = if tiers.contains(&"sonnet") {
                "sonnet"
            } else {
                tiers.first().copied().unwrap_or("sonnet")
            };
            return Ok((runtime, name.into()));
        }
        let model = ["ORCH_CODEX_WORKER_MODEL", "ORCH_CODEX_SMART_MODEL"]
            .iter()
            .filter_map(|k| v.get(*k))
            .find(|m| !m.is_empty() && !m.starts_with('<'))
            .ok_or_else(|| {
                fail("set models.codex_worker or models.codex_smart for the sweep agents")
            })?;
        Ok((runtime, model.clone()))
    }
}
