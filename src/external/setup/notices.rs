use super::uninstall::tool;
use super::{Error, Facts, Session, child, env, variable};
use crate::domain::settings::{self, edit::Draft};

pub(crate) fn hints(facts: &Facts) -> Vec<(&'static str, &'static str)> {
    let mut hints = Vec::new();
    github_hints(facts, &mut hints);
    if !facts.links_only {
        tool_hints(facts, &mut hints);
    }
    if facts.settings.herdr && !facts.links_only {
        use crate::domain::setup::Herdr;
        if facts.integration.herdr == Herdr::Older {
            hints.push((
                "warning",
                "The sidebar needs Herdr 0.9.5. Run herdr update && orch setup --env herdr",
            ));
        }
    }
    if !facts.links_only && crate::domain::setup::HerdrHook::Codex.enabled(&facts.settings) {
        hints.push((
            "Codex",
            "Open /hooks in Codex to review and trust orch guard --codex.",
        ));
    }
    hints.extend(crate::domain::setup::guard_failure_notices(facts).map(|hint| ("warning", hint)));
    let bin = facts.layout.home.join(".local/bin");
    if !env::split_paths(&env::var_os("PATH").unwrap_or_default()).any(|p| p == bin) {
        hints.push(("PATH setup", r#"Add export PATH="$HOME/.local/bin:$PATH" to your shell startup file, then open a new shell."#));
    }
    hints
}

fn github_hints(facts: &Facts, hints: &mut Vec<(&'static str, &'static str)>) {
    let Some(gh) = tool(&facts.layout.orch, "gh") else {
        hints.push((
            "no gh",
            if cfg!(target_os = "macos") {
                "Run brew install gh and gh auth login"
            } else {
                "Run sudo apt-get install gh and gh auth login"
            },
        ));
        return;
    };
    if !child::run(gh, |c| c.args(["auth", "status"])).is_ok_and(|o| o.status.success()) {
        hints.push(("gh logged out", "PR watchers need it: gh auth login"));
    }
}

fn tool_hints(facts: &Facts, hints: &mut Vec<(&'static str, &'static str)>) {
    use crate::domain::setup::{HerdrHook, tools::TOOLS};
    for hook in HerdrHook::ALL
        .into_iter()
        .filter(|h| h.enabled(&facts.settings))
    {
        let name = hook.provider();
        let (status, login): (&[&str], _) = match hook {
            HerdrHook::Claude => (&["auth", "status"], "claude auth login"),
            HerdrHook::Codex => (&["login", "status"], "codex login"),
        };
        let Some(bin) = tool(&facts.layout.orch, name) else {
            hints.extend(
                TOOLS
                    .iter()
                    .find(|t| t.id == name)
                    .map(|t| (name, t.install())),
            );
            continue;
        };
        if !child::run(bin, |c| c.args(status)).is_ok_and(|o| o.status.success()) {
            hints.push((name, login));
        }
    }
}

impl Session {
    pub(crate) fn missing_keys(&self) -> Result<String, Error> {
        let mut draft = Draft::default();
        draft.load(&self.config)?;
        draft.env = settings::exports(variable);
        let keys = ["ORCH_PR_AUTHOR"]
            .into_iter()
            .chain(draft.missing_model_keys())
            .chain(["ORCH_HERDR_BIN", "ORCH_HERDR_SOCKET"]);
        Ok(keys
            .filter(|k| {
                self.facts
                    .settings
                    .placeholders
                    .get(*k)
                    .is_none_or(|v| v.starts_with('<') && v.ends_with('>'))
            })
            .collect::<Vec<_>>()
            .join(" "))
    }

    pub(super) fn verify_guards(&self) -> Result<(), Error> {
        use crate::domain::guard::DENIED;
        use serde_json::{Value, json};
        let command = "git push origin main";
        let cwd = &self.facts.layout.home;
        let event = json!({"cwd":cwd,"tool_input":{"command":command},
            "toolCall":{"name":"run_command","args":{"CommandLine":command}}});
        for agy in [false, true] {
            let mut probe = subprocess::Exec::cmd(super::service_home::executable()?)
                .arg("guard")
                .env("ORCH_CONFIG", &self.facts.settings.path)
                .stdin(event.to_string());
            if agy {
                probe = probe.arg("--agy");
            }
            let out = child::capture_command(probe, std::time::Duration::from_secs(10))?;
            let denied = if agy {
                let reply: Value =
                    serde_json::from_slice(&out.stdout).map_err(std::io::Error::other)?;
                out.status.success()
                    && reply["decision"] == "deny"
                    && reply["reason"].as_str().is_some_and(|s| s.contains("main"))
            } else {
                out.status.code() == Some(i32::from(DENIED))
                    && String::from_utf8_lossy(&out.stderr).contains("main")
            };
            if !denied {
                return Err(Error::Probe(format!(
                    "guard denial probe failed (agy={agy})"
                )));
            }
        }
        Ok(())
    }
}
