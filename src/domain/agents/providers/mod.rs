//! AI tool descriptions in settings order.

pub(crate) mod wizard;
#[macro_use]
mod models;
use crate::domain::settings::schema::Kind;
use models::{Models, global};

/// A worker family and its orchestration contract.
#[derive(Debug)]
pub struct Provider {
    /// Settings name.
    pub name: &'static str,
    /// Executable on PATH.
    pub binary: &'static str,
    /// Herdr agent kind.
    pub kind: &'static str,
    /// Arguments before the model value.
    pub prefix: &'static [&'static str],
    /// Provider-specific launch behavior.
    pub launch: Launch,
    /// Worker and smart model settings. Claude uses named tiers.
    pub(crate) models: Option<Models>,
    /// Recovery command.
    pub resume: &'static str,
}

/// Additional launch arguments and checks.
#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    /// Pass only the model or named tier.
    Named,
    /// Pass the configured reasoning effort.
    Reasoning(&'static str),
    /// Split and pin provider/model.
    Scoped,
    /// Optional workspace trust.
    Trust(&'static str),
    /// Require a report folder and the installed guard.
    Workspace(&'static [&'static str]),
}

pub(super) fn codex_effort(tier: &str) -> crate::domain::settings::Setting {
    match tier {
        "worker" => models::CODEX_WORKER_EFFORT,
        "smart" => models::CODEX_SMART_EFFORT,
        _ => models::CODEX_REVIEW_EFFORT,
    }
}

/// Installed tool definitions.
pub const TOOLS: &[Provider] = &[
    Provider {
        name: "claude",
        binary: "claude",
        kind: "claude",
        prefix: &["--model"],
        launch: Launch::Named,
        models: None,
        resume: "claude --resume",
    },
    Provider {
        name: "codex",
        binary: "codex",
        kind: "codex",
        prefix: &["--no-daemon", "--dangerously-bypass-hook-trust", "--model"],
        launch: Launch::Reasoning("model_reasoning_effort"),
        models: models::CODEX,
        resume: "codex resume",
    },
    Provider {
        name: "pi",
        binary: "pi",
        kind: "pi",
        prefix: &["--provider"],
        launch: Launch::Scoped,
        models: models::PI,
        resume: "session",
    },
    Provider {
        name: "cursor",
        binary: "cursor-agent",
        kind: "cursor",
        prefix: &["--model"],
        launch: Launch::Trust("--trust"),
        models: models!("cursor", "CURSOR"),
        resume: "cursor-agent --resume",
    },
    Provider {
        name: "gemini",
        binary: "agy",
        kind: "agy",
        prefix: &["--model"],
        launch: Launch::Workspace(&["--mode", "accept-edits"]),
        models: models!("gemini", "GEMINI"),
        resume: "agy --conversation",
    },
];

/// Finds a tool by settings name, executable or Herdr kind.
#[must_use]
pub fn find(name: &str) -> Option<&'static Provider> {
    TOOLS
        .iter()
        .find(|tool| [tool.name, tool.binary, tool.kind].contains(&name))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descriptions() {
        for tool in TOOLS {
            assert_eq!(find(tool.binary).unwrap().name, tool.name);
        }
    }
}
