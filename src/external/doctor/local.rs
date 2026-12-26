use super::{
    Context, Exec, Finding, Path, Result, Value, doctor, enabled, files, fs, read, variable,
};
use crate::domain::setup::{HerdrHook, Repair};
use std::os::unix::fs::MetadataExt;
mod records;
pub(crate) use records::binding;
type Probe = (&'static str, &'static str, fn(&Context) -> Result<Finding>);
pub(super) const CHECKS: &[Probe] = &[
    ("Settings", "Run orch-settings.", |ctx| {
        Ok(doctor::configuration(&ctx.values))
    }),
    (
        "Watchers",
        "Inspect the watcher services and their state directory.",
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
        "Check the install clone and its upstream.",
        |ctx| Ok(ctx.install()),
    ),
    (
        "Herdr",
        "Check the Herdr server, binary and socket.",
        Context::agents,
    ),
    (
        "Herdr Claude integration",
        "Install Herdr’s Claude integration.",
        |ctx| Ok(ctx.herdr_hook(HerdrHook::Claude)),
    ),
    (
        "Herdr Codex integration",
        "Install Herdr’s Codex integration.",
        |ctx| Ok(ctx.herdr_hook(HerdrHook::Codex)),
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
        "Codex rules",
        "Run orch setup and read its Codex lines.",
        Context::codex,
    ),
    (
        "Worktrees",
        "Inspect git worktree list in the install and workspace clones.",
        Context::worktrees,
    ),
    (
        "Heavy slots",
        "Run heavy-slot list and inspect its error.",
        |_| Context::slots(),
    ),
    (
        "Bindings",
        "Inspect the bindings directory and rebind stale sessions.",
        Context::bindings,
    ),
];
pub(super) fn unknown() -> Finding {
    Finding::bad("unknown: fix settings first")
}

impl Context {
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
        Finding::good("Gemini rules and guard are installed.")
    }
    pub(super) fn codex(&self) -> Result<Finding> {
        if self.values.is_empty() {
            return Ok(unknown());
        }
        if !enabled(&self.values, "codex") {
            return Ok(Finding::good("Codex is disabled."));
        }
        let path = self.codex.join("AGENTS.md");
        if !path.is_file()
            || !same(&path, &self.home.join(".claude/CLAUDE.md")) && !doctor::markers(&read(&path)?)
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
        Ok(Finding::good("Codex rules are installed."))
    }
    pub(super) fn skills(&self) -> Result<Finding> {
        if !enabled(&self.values, "codex") {
            return Ok(Finding::good("Codex is disabled."));
        }
        let skills = self.home.join(".agents/skills");
        let missing = files(&self.clone.join("skills"))?
            .into_iter()
            .filter(|p| p.is_dir())
            .filter_map(|p| {
                let name = p.file_name()?;
                (!same(&p, &skills.join(name))).then(|| name.to_string_lossy().into_owned())
            })
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            return Ok(Finding::bad(format!(
                "Run orch setup; not linked in ~/.agents/skills: {}.",
                missing.join(", ")
            ))
            .with_repair(Repair::Codex));
        }
        Ok(Finding::good("Codex rules and skills are installed."))
    }
}
pub(super) fn watcher_health(values: &crate::domain::settings::Values, dir: &Path) -> Finding {
    if values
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
