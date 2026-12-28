pub(super) fn agent_error(out: &std::process::Output) -> super::Error {
    for bytes in [&out.stdout, &out.stderr] {
        if serde_json::from_slice::<serde_json::Value>(bytes)
            .is_ok_and(|v| v["error"]["code"] == "server_not_running")
        {
            return super::Error::Offline;
        }
    }
    std::io::Error::other("agent list failed").into()
}

#[test]
fn stopped_server_is_distinct_from_other_herdr_errors() {
    use std::os::unix::process::ExitStatusExt;
    let mut out = std::process::Output {
        status: std::process::ExitStatus::from_raw(256),
        stdout: Vec::new(),
        stderr: br#"{"error":{"code":"server_not_running"}}"#.to_vec(),
    };
    assert!(matches!(agent_error(&out), super::Error::Offline));
    out.stderr = b"permission denied".to_vec();
    assert!(matches!(agent_error(&out), super::Error::Io(_)));
}

use super::{Context, Finding, PathBuf, variable};
use crate::{
    domain::{
        doctor::enabled,
        setup::{HerdrHook, Repair},
    },
    external::setup::herdr_hook::{STATUS, Status, command, status},
};

impl Context {
    pub(super) fn herdr_hook(&self, hook: HerdrHook) -> Finding {
        if self.values.is_empty() {
            return super::local::unknown();
        }
        let (name, repair, consequence) = details(hook);
        if !enabled(&self.values, hook.provider()) {
            return Finding::good(format!("{name} is disabled."));
        }
        if self.values.get("ORCH_ENV").is_some_and(|env| env == "none") {
            return Finding::good("Herdr is disabled in setup.");
        }
        let problem = match self.hook_status(hook) {
            Status::Current => {
                return Finding::good(format!("Herdr’s {name} integration is current."));
            }
            Status::Missing => "missing",
            Status::Outdated => "outdated",
            Status::Invalid(reason) => {
                return Finding::bad(format!(
                    "Herdr’s {name} integration needs attention. {reason}. Fix the file, then run orch setup."
                ));
            }
            Status::Unavailable => {
                return Finding::bad(format!(
                    "Herdr’s {name} integration is unverified. {consequence} Start Herdr and enable the {name} hooks, then press r."
                ));
            }
        };
        Finding::refresh(format!(
            "Herdr’s {name} integration is {problem}. {consequence} Run orch setup."
        ))
        .with_repair(repair)
    }

    pub(super) fn kit_checks(&self) -> Vec<super::Check> {
        let mut checks = if self.values.is_empty() {
            Vec::new()
        } else {
            crate::external::setup::kit_checks(&self.values)
        };
        for hook in HerdrHook::ALL {
            checks.push(super::checked(
                hook.label(),
                "Start Herdr and enable the integration.",
                Ok(self.herdr_hook(hook)),
            ));
        }
        checks
    }

    fn hook_status(&self, hook: HerdrHook) -> Status {
        let dir = match hook {
            HerdrHook::Codex => self.codex.clone(),
            HerdrHook::Claude => variable("CLAUDE_CONFIG_DIR")
                .and_then(|p| std::path::absolute(p).ok())
                .unwrap_or_else(|| self.home.join(".claude")),
        };
        let bin = crate::external::setup::herdr_binary(&self.home);
        self.run(command(&bin, &STATUS, &dir, hook))
            .map_or(Status::Unavailable, |text| status(&text, &dir, hook))
    }
}

impl Context {
    pub(super) fn guards(&self) -> Finding {
        if self.values.is_empty() {
            return super::local::unknown();
        }
        let mut disabled = Vec::new();
        if enabled(&self.values, "codex")
            && matches!(
                crate::external::setup::herdr_hook::codex_hooks(&self.codex),
                Ok(Some(false))
            )
        {
            disabled.push("Codex hooks are off (features.hooks = false). The Bash guard does not run for Codex.");
        }
        let missing = self.guard_files(&mut disabled);
        if !disabled.is_empty() {
            return disabled_hooks(&disabled, &missing);
        }
        if missing.is_empty() {
            return Finding::good("No missing guard scripts found.");
        }
        Finding::bad(missing.join(". ")).with_repair(Repair::Guards)
    }

    fn guard_files(&self, disabled: &mut Vec<&'static str>) -> Vec<String> {
        let claude =
            variable("CLAUDE_CONFIG_DIR").map_or_else(|| self.home.join(".claude"), PathBuf::from);
        let settings = claude.join("settings.json");
        let mut missing = vec![];
        for path in [
            settings.clone(),
            self.codex.join("hooks.json"),
            self.home
                .join(".gemini/config/plugins/ai-agent-orchestration/hooks.json"),
        ] {
            let Some(doc) = std::fs::read(&path)
                .ok()
                .and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok())
            else {
                continue;
            };
            if path == settings && enabled(&self.values, "claude") && doc["disableAllHooks"] == true
            {
                disabled.push("Claude hooks are off (disableAllHooks). The Bash guard does not run for Claude.");
            }
            missing.extend(missing_scripts(&doc, &self.home, &path));
        }
        missing
    }
}

fn details(hook: HerdrHook) -> (&'static str, Repair, &'static str) {
    match hook {
        HerdrHook::Claude => (
            "Claude",
            Repair::HerdrClaude,
            "Architects cannot hand over when their memory is full without a working hook.",
        ),
        HerdrHook::Codex => (
            "Codex",
            Repair::HerdrCodex,
            "Codex workers get no warning when their memory is full.",
        ),
    }
}

fn missing_scripts(
    doc: &serde_json::Value,
    home: &std::path::Path,
    path: &std::path::Path,
) -> Vec<String> {
    crate::domain::setup::scripts(doc, home)
        .filter(|script| matches!(script.try_exists(), Ok(false)))
        .map(|script| format!("{} references missing {}", path.display(), script.display()))
        .collect()
}

fn disabled_hooks(disabled: &[&str], missing: &[String]) -> Finding {
    let mut finding = Finding::bad(disabled.join(" "));
    finding.needs_you = disabled
        .iter()
        .map(|msg| {
            if msg.starts_with("Claude") {
                "Set disableAllHooks = false in Claude settings.json, then run orch setup.".into()
            } else {
                "Set features.hooks = true in Codex config.toml, then run orch setup.".into()
            }
        })
        .collect();
    finding.message = finding.needs_you.join(" ");
    if !missing.is_empty() {
        finding.message = format!("{}. {}", missing.join(". "), finding.message);
        finding.repair = Some(Repair::Guards);
    }
    finding
}
