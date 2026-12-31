use crate::domain::settings::{self, Values};
use crate::domain::setup::Repair;
use serde_json::{Value, json};
pub(crate) mod advice;
pub(crate) mod models;
pub(crate) mod version;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Remedy {
    #[default]
    Manual,
    Refresh,
}

#[derive(Clone, Default)]
pub(crate) struct Finding {
    pub(crate) cleanup: Vec<Cleanup>,
    pub(crate) needs_you: Vec<String>,
    pub(crate) remedy: Remedy,
    pub(crate) ok: bool,
    pub(crate) message: String,
    pub(crate) changes: Vec<Change>,
    pub(crate) command: Vec<String>,
    pub(crate) repair: Option<Repair>,
}
#[derive(Clone)]
pub(crate) enum Cleanup {
    Slots,
    Prune {
        clone: String,
        count: usize,
        fingerprint: String,
    },
    Retire {
        name: String,
        fingerprint: String,
    },
}
impl Cleanup {
    pub(crate) fn description(&self) -> String {
        match self {
            Self::Slots => "Prune dead heavy-slot records".into(),
            Self::Prune { clone, count, .. } => {
                format!("Prune {count} stale worktree records in {clone}")
            }
            Self::Retire { name, .. } => format!("Move {name} to bindings/retired"),
        }
    }
    pub(crate) fn arguments(&self) -> Vec<String> {
        match self {
            Self::Slots => vec!["prune-slots".into()],
            Self::Prune {
                clone, fingerprint, ..
            } => vec!["prune".into(), clone.clone(), fingerprint.clone()],
            Self::Retire { name, fingerprint } => {
                vec!["retire".into(), name.clone(), fingerprint.clone()]
            }
        }
    }
}
#[derive(Clone)]
pub(crate) struct Change {
    pub(crate) key: &'static str,
    pub(crate) current: String,
    pub(crate) model: String,
}
impl Finding {
    pub(crate) fn refresh(text: impl Into<String>) -> Self {
        Self {
            remedy: Remedy::Refresh,
            ..Self::bad(text)
        }
    }
    pub(crate) fn with_repair(mut self, repair: Repair) -> Self {
        self.repair = Some(repair);
        self
    }
    pub(crate) fn good(text: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: text.into(),
            ..Self::default()
        }
    }
    pub(crate) fn bad(text: impl Into<String>) -> Self {
        Self {
            message: text.into(),
            ..Self::default()
        }
    }
    pub(crate) fn json(&self) -> Value {
        let changes: Vec<_> = self
            .changes
            .iter()
            .map(|c| json!({"key":c.key,"current":c.current,"model":c.model}))
            .collect();
        json!({"ok":self.ok,"message":self.message,"changes":changes,"command":self.command})
    }
}
#[derive(Clone)]
pub(crate) struct Check {
    pub(crate) name: String,
    pub(crate) hint: String,
    pub(crate) result: Finding,
}
impl Check {
    pub(crate) fn line(&self) -> String {
        let status = if self.result.ok { "ok" } else { "problem" };
        format!("{status}  {}: {}", self.name, self.result.message).replace(char::is_control, " ")
    }
}
pub(crate) fn command(args: &[String]) -> String {
    shlex::try_join(args.iter().map(String::as_str)).unwrap_or_default()
}
pub(crate) fn enabled(values: &Values, family: &str) -> bool {
    values
        .get("ORCH_PROVIDERS")
        .is_some_and(|v| v.split(',').any(|s| s == family))
}
pub(crate) fn filled(v: &str) -> bool {
    !(v.is_empty() || v.starts_with('<') && v.ends_with('>'))
}
pub(crate) fn model_keys(family: &str) -> impl Iterator<Item = &'static settings::Setting> {
    let tool = crate::domain::agents::providers::wizard::TOOLS
        .iter()
        .find(|tool| tool.id == family);
    settings::settings().filter(move |s| {
        tool.is_some_and(|t| {
            t.models.contains(&s.key) || t.id == "pi" && s.key == "models.pi_models"
        })
    })
}
pub(crate) fn configuration(values: &Values) -> Finding {
    let Some(providers) = values.get("ORCH_PROVIDERS") else {
        return Finding::bad("Run orch-settings for the file or environment error.");
    };
    let missing = providers
        .split(',')
        .filter(|p| {
            *p != "pi" && (*p == "claude" || !model_keys(p).any(|s| filled(&values[s.env])))
        })
        .flat_map(model_keys)
        .filter(|s| !filled(&values[s.env]))
        .map(|s| s.key)
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Finding::bad(format!(
            "Set the missing models on the Models tab ({}).",
            missing.join(", ")
        ));
    }
    Finding::good("Settings resolve and enabled families have their required models.")
}
pub(crate) fn watchers(author: bool, age: impl Fn(&str) -> Option<f64>) -> Finding {
    let late = late_watchers(author, age);
    if late.is_empty() {
        return Finding::good("Configured producer heartbeats are fresh.");
    }
    Finding::bad(format!(
        "Restart the missing or stale watchers ({}).",
        late.join(", ")
    ))
}
pub(crate) fn late_watchers(author: bool, age: impl Fn(&str) -> Option<f64>) -> Vec<&'static str> {
    [
        "context", "workers", "hog", "balance", "host", "audit", "pulls", "todo", "answers",
        "inbox",
    ]
    .into_iter()
    .filter(|s| author || !matches!(*s, "audit" | "pulls"))
    .filter(|name| age(name).is_none_or(|v| v > if *name == "audit" { 4500.0 } else { 900.0 }))
    .collect()
}
pub(crate) fn markers(text: &str) -> bool {
    use crate::domain::setup::{END, START};
    text.split('\n')
        .map(|s| s.strip_suffix('\r').unwrap_or(s))
        .filter(|s| matches!(*s, START | END))
        .eq([START, END])
}
#[cfg(test)]
mod tests;
