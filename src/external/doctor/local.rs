use super::{
    Context, Exec, Finding, Path, Result, Value, doctor, enabled, files, fs, read, variable,
};
use crate::domain::setup::Repair;
use std::os::unix::fs::MetadataExt;
mod bindings;
mod records;
mod worktrees;
use crate::domain::doctor::Cleanup;
pub(super) use bindings::retire;
use sha2::{Digest, Sha256};
pub(super) use worktrees::prune;

fn fingerprint(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
pub(crate) use records::binding;
pub(super) use records::prune_slots;
type Probe = (&'static str, &'static str, fn(&Context) -> Result<Finding>);
pub(super) const CHECKS: &[Probe] = &[
    ("Settings", "Run orch-settings.", |ctx| {
        Ok(doctor::configuration(&ctx.values))
    }),
    (
        "Watchers",
        "Restart the watcher services and restore access to their state directory.",
        |ctx| {
            let result = ctx.watchers();
            Ok(if result.ok {
                result
            } else {
                result.with_repair(Repair::Watchers)
            })
        },
    ),
    (
        "Install",
        "Restore access to the install clone and its upstream.",
        |ctx| Ok(ctx.install()),
    ),
    (
        "Herdr",
        "Start Herdr and verify its binary and socket paths.",
        Context::agents,
    ),
    (
        "Guard hooks",
        "Run orch setup to restore guard hooks.",
        |ctx| Ok(ctx.guards()),
    ),
    (
        "Gemini rules",
        "Run orch setup to restore the Gemini plugin.",
        |ctx| Ok(ctx.gemini()),
    ),
    (
        "Worktrees",
        "Restore access to your clones, then press r.",
        |ctx| Ok(ctx.worktrees()),
    ),
    (
        "Heavy slots",
        "Restore access to the heavy-slot directory, then press r.",
        |_| Context::slots(),
    ),
    (
        "Bindings",
        "Restore access to the bindings directory, then press r.",
        Context::bindings,
    ),
];
pub(super) fn unknown() -> Finding {
    Finding::bad("unknown: fix settings first")
}

impl Context {
    pub(super) fn github(&self) -> Result<Finding> {
        let output = self.output(Exec::cmd("gh").args(["auth", "status"]))?;
        Ok(if output.status.success() {
            Finding::good("GitHub CLI is signed in.")
        } else {
            Finding::bad("GitHub authentication failed. Run gh auth login.")
        })
    }
    fn watchers(&self) -> Finding {
        watcher_health(&self.values, &self.state.join("watchers"))
    }
    pub(super) fn agents(&self) -> Result<Finding> {
        let mut cmd = Exec::cmd(self.herdr()).args(["agent", "list"]);
        if variable("HERDR_SOCKET_PATH").is_none()
            && let Some(socket) = self
                .values
                .get("ORCH_HERDR_SOCKET")
                .filter(|s| !s.is_empty())
        {
            cmd = cmd.env("HERDR_SOCKET_PATH", socket);
        }
        let out = self.output(cmd)?;
        if !out.status.success() {
            return Err(super::herdr_hook::agent_error(&out));
        }
        let data: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        let agents = data["result"]["agents"]
            .as_array()
            .filter(|a| a.iter().all(Value::is_object))
            .ok_or_else(|| std::io::Error::other("invalid agents"))?;
        Ok(Finding::good(format!(
            "Reachable. {} agents registered.",
            agents.len()
        )))
    }
    pub(super) fn gemini(&self) -> Finding {
        if self.values.is_empty() {
            return unknown();
        }
        if !enabled(&self.values, "gemini") {
            return Finding::good("Gemini is disabled.");
        }
        let dir = self
            .home
            .join(".gemini/config/plugins/ai-agent-orchestration");
        if ["plugin.json", "hooks.json", "rules/AGENTS.md"]
            .iter()
            .any(|p| !dir.join(p).is_file())
        {
            return Finding::bad("Run orch setup to restore the Gemini plugin, guard and rules.")
                .with_repair(Repair::Gemini);
        }
        Finding::good("Gemini plugin files are present.")
    }
    pub(super) fn codex(&self) -> Result<Finding> {
        self.codex_rules(false)
    }
    pub(super) fn codex_rules(&self, planned: bool) -> Result<Finding> {
        if self.values.is_empty() {
            return Ok(unknown());
        }
        if !enabled(&self.values, "codex") {
            return Ok(Finding::good("Codex is disabled."));
        }
        let path = self.codex.join("AGENTS.md");
        if !planned
            && (!path.is_file()
                || !same(&path, &self.home.join(".claude/CLAUDE.md"))
                    && !doctor::markers(&read(&path)?))
        {
            return Ok(
                Finding::bad("Run orch setup and fix any Codex marker problem it reports.")
                    .with_repair(Repair::Codex),
            );
        }
        let other = self.codex.join("AGENTS.override.md");
        if other.is_file() && !read(&other)?.trim().is_empty() {
            return Ok(Finding::bad(
                "Empty or remove AGENTS.override.md; it hides the Codex rules.",
            ));
        }
        Ok(Finding::good("Codex instructions are in place."))
    }
}
pub(super) fn watcher_health(values: &crate::domain::settings::Values, dir: &Path) -> Finding {
    if variable("ORCH_WATCHERS_SERVICE").as_deref() == Some("0")
        || values
            .get("ORCH_WATCHERS_SERVICE")
            .is_some_and(|v| v == "0")
    {
        return Finding::good("Watcher services are disabled (watchers.service = false).");
    }
    let author = values.get("ORCH_PR_AUTHOR").is_some_and(|s| !s.is_empty());
    doctor::watchers(author, |name| {
        let meta = dir.join(format!("{name}.heartbeat")).metadata().ok()?;
        meta.is_file()
            .then(|| meta.modified().ok())??
            .elapsed()
            .ok()
            .map(|age| age.as_secs_f64())
    })
}

fn same(path: &Path, target: &Path) -> bool {
    let (Ok(a), Ok(b)) = (fs::metadata(path), fs::metadata(target)) else {
        return false;
    };
    a.ino() == b.ino() && a.dev() == b.dev()
}
