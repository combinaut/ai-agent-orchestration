use super::{Context, Duration, Exec, Finding, Instant, Probes, Value, doctor, variable};
use crate::domain::agents::providers::wizard::TOOLS;
use std::thread;
use subprocess::Redirection;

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
    pub(crate) fn installed() -> Self {
        Self::good(format!("orch {} installed", env!("CARGO_PKG_VERSION")))
    }

    pub(crate) fn rows(&self) -> impl Iterator<Item = String> {
        let mark = match self.state {
            DoneState::Ok => "✔",
            DoneState::Pending => "☐",
            DoneState::Failed => "✘",
        };
        std::iter::once(format!("{mark} {}", self.label))
            .chain(self.fix.iter().map(|fix| format!("  {fix}")))
    }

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DoneTask {
    Herdr,
    Tool(usize),
    Hooks,
    Github,
}

impl DoneTask {
    pub(crate) fn for_setup(herdr: bool, form: &crate::domain::setup::tools::Form) -> Vec<Self> {
        let tools = form.available().filter_map(|(i, t)| {
            matches!(t.id, "claude" | "codex" | "gemini").then_some(Self::Tool(i))
        });
        herdr
            .then_some(Self::Herdr)
            .into_iter()
            .chain(tools)
            .chain([Self::Hooks, Self::Github])
            .collect()
    }

    pub(crate) fn label(self) -> String {
        match self {
            Self::Herdr => "Checking Herdr".into(),
            Self::Tool(i) => format!("Checking {} sign-in", TOOLS[i].name),
            Self::Hooks => "Checking hooks and skills".into(),
            Self::Github => "Checking GitHub sign-in".into(),
        }
    }

    fn run(self, ctx: &Context) -> DoneCheck {
        match self {
            Self::Herdr => check_herdr(ctx),
            Self::Tool(i) => check_one_tool(ctx, TOOLS[i].id, TOOLS[i].name),
            Self::Hooks => check_hooks(ctx),
            Self::Github => check_gh(ctx),
        }
    }
}

pub(crate) fn verify_done(
    probes: Probes,
    tasks: &[DoneTask],
    report: impl Fn(usize, DoneCheck) + Sync,
) {
    let mut ctx = Context::new(probes);
    ctx.deadline = Instant::now() + Duration::from_secs(3);
    thread::scope(|scope| {
        let (report, ctx) = (&report, &ctx);
        for (i, &task) in tasks.iter().enumerate() {
            scope.spawn(move || report(i, task.run(ctx)));
        }
    });
}

fn check_herdr(ctx: &Context) -> DoneCheck {
    match ctx.agents() {
        Err(super::Error::Offline) => return DoneCheck::good("Herdr will start on Enter"),
        Err(_) => {
            return DoneCheck::bad("Herdr check failed", "Check the Herdr binary and socket.");
        }
        Ok(_) => (),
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
            .and_then(|finding| {
                if finding.ok {
                    ctx.skills()
                } else {
                    Ok(finding)
                }
            })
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

fn check_one_tool(ctx: &Context, id: &str, name: &str) -> DoneCheck {
    let (program, args): (&str, &[&str]) = match id {
        "claude" => ("claude", &["auth", "status"]),
        "codex" => ("codex", &["login", "status"]),
        _ => ("agy", &["usage", "--json"]),
    };
    let command = Exec::cmd(program).args(args).stdin(Redirection::Null);
    if ctx
        .probes
        .run(command, super::super::setup::child::LIMIT)
        .is_ok_and(|output| output.status.success())
    {
        DoneCheck::good(format!("{name} signed in"))
    } else {
        DoneCheck::pending(format!("{name}: sign-in needed"))
    }
}
