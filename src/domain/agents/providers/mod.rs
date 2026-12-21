//! AI tool descriptions in settings order.

/// A worker family and its orchestration contract.
#[derive(Debug)]
pub struct Provider {
    /// Settings name.
    pub name: &'static str,
    /// Executable on PATH and Herdr kind.
    pub binary: &'static str,
    /// Herdr agent kind.
    pub kind: &'static str,
    /// Arguments before the model value.
    pub prefix: &'static [&'static str],
    /// Provider-specific launch behavior.
    pub launch: Launch,
    /// Worker and smart model settings. Claude uses named tiers.
    pub models: Option<[&'static str; 2]>,
    /// Native delivery route, if available.
    pub message: Option<&'static str>,
    /// Local context or usage source, if available.
    pub usage: Option<&'static str>,
    /// Operational restrictions.
    pub sandbox: &'static str,
    /// Eligible reviewer families.
    pub reviewers: &'static [&'static str],
    /// Recovery command.
    pub resume: &'static str,
}

/// Additional launch arguments and checks.
#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    /// Select an enabled Claude tier.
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

const INDEPENDENT: &[&str] = &["claude", "codex", "pi", "cursor", "gemini"];

/// Installed tool definitions.
pub const TOOLS: &[Provider] = &[
    Provider {
        name: "claude",
        binary: "claude",
        kind: "claude",
        prefix: &["--model"],
        launch: Launch::Named,
        models: None,
        message: Some("SendMessage"),
        usage: Some("~/.claude/context-usage"),
        sandbox: "Shared Bash guard",
        reviewers: INDEPENDENT,
        resume: "claude --resume",
    },
    Provider {
        name: "codex",
        binary: "codex",
        kind: "codex",
        prefix: &["--no-daemon", "--dangerously-bypass-hook-trust", "--model"],
        launch: Launch::Reasoning("model_reasoning_effort"),
        models: Some(["ORCH_CODEX_WORKER_MODEL", "ORCH_CODEX_SMART_MODEL"]),
        message: Some("codex queue --thread"),
        usage: Some("CODEX_HOME/sessions"),
        sandbox: "Escalate shared writes. Hook trust bypass is for owned work only.",
        reviewers: INDEPENDENT,
        resume: "codex resume",
    },
    Provider {
        name: "pi",
        binary: "pi",
        kind: "pi",
        prefix: &["--provider"],
        launch: Launch::Scoped,
        models: Some(["ORCH_PI_WORKER_MODEL", "ORCH_PI_SMART_MODEL"]),
        message: None,
        usage: Some("~/.pi/agent/sessions"),
        sandbox: "DeepSeek requires personal repository consent",
        reviewers: INDEPENDENT,
        resume: "session",
    },
    Provider {
        name: "cursor",
        binary: "cursor-agent",
        kind: "cursor",
        prefix: &["--model"],
        launch: Launch::Trust("--trust"),
        models: Some(["ORCH_CURSOR_WORKER_MODEL", "ORCH_CURSOR_SMART_MODEL"]),
        message: None,
        usage: None,
        sandbox: "Omit trust for external reviews",
        reviewers: INDEPENDENT,
        resume: "cursor-agent --resume",
    },
    Provider {
        name: "gemini",
        binary: "agy",
        kind: "agy",
        prefix: &["--model"],
        launch: Launch::Workspace(&["--mode", "accept-edits"]),
        models: Some(["ORCH_GEMINI_WORKER_MODEL", "ORCH_GEMINI_SMART_MODEL"]),
        message: None,
        usage: Some("~/.gemini/antigravity-cli/conversations"),
        sandbox: "Installed guard and restricted signal entry point. Sensitive changes require strong review.",
        reviewers: &["claude", "codex"],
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
        assert_eq!(TOOLS.len(), 5);
        for tool in TOOLS {
            assert_eq!(find(tool.binary).unwrap().name, tool.name);
            assert_ne!(tool.prefix.len(), 0);
            assert_ne!(tool.sandbox, "");
        }
    }
    #[test]
    fn policies() {
        assert_eq!(find("agy").unwrap().reviewers, ["claude", "codex"]);
        assert_eq!(find("codex").unwrap().message, Some("codex queue --thread"));
        assert_eq!(
            find("cursor-agent").unwrap().launch,
            Launch::Trust("--trust")
        );
        assert_eq!(find("pi").unwrap().launch, Launch::Scoped);
        assert_eq!(find("claude").unwrap().message, Some("SendMessage"));
    }
}
