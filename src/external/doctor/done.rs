use super::{Context, Duration, Exec, Finding, Instant, Probes, Value, doctor, variable};
use crate::domain::agents::providers::wizard::TOOLS;
use std::thread;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DoneState {
    Ok,
    Pending,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DoneCheck {
    pub state: DoneState,
    pub label: String,
    pub fix: Option<String>,
}

impl DoneCheck {
    pub(crate) fn good(label: impl Into<String>) -> Self {
        Self {
            state: DoneState::Ok,
            label: label.into(),
            fix: None,
        }
    }

    pub(crate) fn pending(label: impl Into<String>) -> Self {
        Self {
            state: DoneState::Pending,
            label: label.into(),
            fix: None,
        }
    }

    pub(crate) fn bad(label: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            state: DoneState::Failed,
            label: label.into(),
            fix: Some(fix.into()),
        }
    }
}

pub(crate) fn verify_done(herdr_enabled: bool, enabled: &[bool]) -> Vec<DoneCheck> {
    let mut ctx = Context::new(Probes::default());
    ctx.deadline = Instant::now() + Duration::from_secs(3);
    let (herdr, hooks, gh, tools) = thread::scope(|s| {
        let h = s.spawn(|| herdr_enabled.then(|| check_herdr(&ctx)));
        let k = s.spawn(|| check_hooks(&ctx));
        let g = s.spawn(|| check_gh(&ctx));
        let t = s.spawn(|| check_tools(&ctx, enabled));
        (
            h.join().ok().flatten(),
            k.join().ok(),
            g.join().ok(),
            t.join().unwrap_or_default(),
        )
    });
    let mut out = vec![DoneCheck::good(format!(
        "orch {} installed",
        env!("CARGO_PKG_VERSION")
    ))];
    out.extend(herdr);
    out.extend(tools);
    out.extend(hooks);
    out.extend(gh);
    out
}

fn check_herdr(ctx: &Context) -> DoneCheck {
    if ctx.agents().is_err() {
        return DoneCheck::bad("Herdr server not running", "Start Herdr with `herdr`.");
    }
    let mut cmd = Exec::cmd(ctx.herdr()).args(["plugin", "list", "--json"]);
    if variable("HERDR_SOCKET_PATH").is_none()
        && let Some(socket) = ctx
            .values
            .get("ORCH_HERDR_SOCKET")
            .filter(|s| !s.is_empty())
    {
        cmd = cmd.env("HERDR_SOCKET_PATH", socket);
    }
    let active = ctx
        .run(cmd)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v["result"]["plugins"].as_array().cloned())
        .is_some_and(|list| {
            list.iter()
                .any(|p| p["plugin_id"] == "combinaut.agents" && p["enabled"] == true)
        });
    if active {
        DoneCheck::good("Herdr reloaded · sidebar on")
    } else {
        DoneCheck::bad(
            "Herdr sidebar plugin is not active",
            "Run `herdr server reload-config` or restart Herdr.",
        )
    }
}

fn check_hooks(ctx: &Context) -> DoneCheck {
    let findings = [
        doctor::configuration(&ctx.values),
        ctx.gemini(),
        ctx.codex()
            .unwrap_or_else(|e| Finding::bad(format!("Codex rules check failed: {e}"))),
    ];
    if findings.iter().all(|f| f.ok) {
        DoneCheck::good("Hooks and skills in place")
    } else {
        let fix = findings
            .iter()
            .find(|f| !f.ok)
            .map_or_else(|| "Run `orch doctor`.".into(), |f| f.message.clone());
        DoneCheck::bad("Hooks and skills need attention", fix)
    }
}

fn check_gh(ctx: &Context) -> DoneCheck {
    if which::which("gh").is_err() {
        return DoneCheck::bad(
            "Watchers cannot reach GitHub",
            "Install GitHub CLI (`gh`) and run `gh auth login`.",
        );
    }
    if ctx.run(Exec::cmd("gh").args(["auth", "status"])).is_ok() {
        DoneCheck::good("Watchers can reach GitHub")
    } else {
        DoneCheck::pending("GitHub: not signed in yet, the PR watchers need it. Enter signs you in")
    }
}

fn check_one_tool(ctx: &Context, id: &str, name: &str) -> Option<DoneCheck> {
    let (program, args): (&str, &[&str]) = match id {
        "claude" => ("claude", &["auth", "status"]),
        "codex" => ("codex", &["login", "status"]),
        _ => ("agy", &["usage", "--json"]),
    };
    ctx.run(Exec::cmd(program).args(args))
        .is_ok()
        .then(|| DoneCheck::good(format!("{name} signed in")))
}

fn check_tools(ctx: &Context, enabled: &[bool]) -> Vec<DoneCheck> {
    thread::scope(|s| {
        let handles: Vec<_> = TOOLS
            .iter()
            .zip(enabled)
            .filter(|(t, on)| **on && matches!(t.id, "claude" | "codex" | "gemini"))
            .map(|(tool, _)| s.spawn(move || check_one_tool(ctx, tool.id, tool.name)))
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect()
    })
}
