use super::{Error, Facts, Session, child, env, fs, variable};
use crate::domain::settings::{self, edit::Draft};

pub(crate) fn hints(facts: &Facts) -> Vec<(&'static str, &'static str)> {
    let mut hints = Vec::new();
    if which::which("gh").is_err() {
        hints.push((
            "no gh",
            "PR watchers need it: install gh and run gh auth login",
        ));
    } else if !child::run("gh", |c| c.args(["auth", "status"])).is_ok_and(|o| o.status.success()) {
        hints.push(("gh logged out", "PR watchers need it: gh auth login"));
    }
    if facts.settings.herdr && !facts.links_only {
        use crate::domain::setup::{Herdr, Sidebar};
        if facts.integration.herdr == Herdr::Older {
            hints.push((
                "warning",
                "The sidebar needs Herdr 0.9.5. Run herdr update && orch setup --env herdr",
            ));
        } else if facts.integration.sidebar == Sidebar::Unavailable {
            hints.push(("warning", super::apply::PYTHON_FIX));
        }
    }
    let bin = facts.layout.home.join(".local/bin");
    if !env::split_paths(&env::var_os("PATH").unwrap_or_default()).any(|p| p == bin) {
        hints.push(("PATH setup", r#"Add export PATH="$HOME/.local/bin:$PATH" to your shell startup file, then open a new shell."#));
    }
    hints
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

    pub(crate) fn guard_links(&self) -> Result<Vec<String>, Error> {
        let layout = &self.facts.layout;
        ["hooks/guard-bash.py", "hooks/guard-bash-agy.py"]
            .map(|name| {
                let link = layout.claude().join(name);
                if !link.is_file() || fs::read_link(&link)? != layout.repo.join(name) {
                    return Err(Error::Refused(format!(
                        "invalid guard link {}",
                        link.display()
                    )));
                }
                Ok(link.display().to_string())
            })
            .into_iter()
            .collect()
    }
}
