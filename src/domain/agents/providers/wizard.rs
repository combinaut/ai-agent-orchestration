pub(crate) struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub commands: &'static [&'static str],
    pub local: bool,
    settings_order: usize,
    pub models: [&'static str; 2],
    pub defaults: [&'static str; 2],
    pub known: &'static [&'static str],
}

pub(crate) const CLAUDE_INSTALL: &str = "curl -fsSL https://claude.ai/install.sh | bash";

const CLAUDE_MODELS: &[&str] = &[
    "claude-fable-5-2",
    "claude-opus-5-6",
    "claude-opus-5-5",
    "claude-sonnet-5-6",
    "claude-haiku-5-5",
];
const CODEX_MODELS: &[&str] = &[
    "gpt-5.6-terra",
    "gpt-6.1-sol",
    "gpt-6.2-sol",
    "gpt-6.3-astra",
];
const GEMINI_MODELS: &[&str] = &[
    "gemini-4-neon-medium",
    "gemini-4-neon-high",
    "gemini-4-hydrogen-medium",
];
const CURSOR_MODELS: &[&str] = &["grok-4.7-medium", "grok-4.7-high"];
const PI_MODELS: &[&str] = &[];

pub(crate) const TOOLS: &[Tool] = &[
    Tool {
        id: "claude",
        name: "Claude Code",
        commands: &["claude"],
        local: false,
        settings_order: 0,
        models: ["models.coordinator", "models.architect"],
        defaults: ["claude-opus-5-6"; 2],
        known: CLAUDE_MODELS,
    },
    Tool {
        id: "codex",
        name: "Codex",
        commands: &["codex"],
        local: false,
        settings_order: 1,
        models: ["models.codex_worker", "models.codex_smart"],
        defaults: ["gpt-6.2-sol", "gpt-6.3-astra"],
        known: CODEX_MODELS,
    },
    Tool {
        id: "gemini",
        name: "Gemini (agy)",
        commands: &["agy"],
        local: false,
        settings_order: 4,
        models: ["models.gemini_worker", "models.gemini_smart"],
        defaults: ["gemini-4-hydrogen-medium", "gemini-4-neon-high"],
        known: GEMINI_MODELS,
    },
    Tool {
        id: "cursor",
        name: "Cursor",
        commands: &["cursor-agent", "agent"],
        local: false,
        settings_order: 3,
        models: ["models.cursor_worker", "models.cursor_smart"],
        defaults: ["grok-4.7-medium", "grok-4.7-high"],
        known: CURSOR_MODELS,
    },
    Tool {
        id: "pi",
        name: "pi",
        commands: &["pi"],
        local: true,
        settings_order: 2,
        models: ["models.pi_worker", "models.pi_smart"],
        defaults: [""; 2],
        known: PI_MODELS,
    },
];

pub(crate) const fn ids() -> [&'static str; TOOLS.len()] {
    let mut ids = [""; TOOLS.len()];
    let mut i = 0;
    while i < TOOLS.len() {
        ids[TOOLS[i].settings_order] = TOOLS[i].id;
        i += 1;
    }
    ids
}

impl Tool {
    pub(crate) fn valid_model(&self, text: &str) -> bool {
        let text = if self.id == "claude" {
            text.strip_suffix("[1m]").unwrap_or(text)
        } else {
            text
        };
        if text.is_empty() {
            return false;
        }
        !text.starts_with('-')
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-/:@+".contains(&b))
            && (!self.local
                || text
                    .split_once('/')
                    .is_some_and(|(p, m)| !p.is_empty() && !m.is_empty()))
    }

    pub(crate) fn install(&self) -> &'static str {
        match self.id {
            "claude" => CLAUDE_INSTALL,
            "codex" => "npm install -g @openai/codex",
            "gemini" => "curl -fsSL https://antigravity.google/cli/install.sh | bash",
            "cursor" => "curl -fsSL https://cursor.com/install | bash",
            "pi" => "curl -fsSL https://pi.dev/install.sh | sh",
            _ => unreachable!(),
        }
    }

    pub(crate) fn detected(&self, mut available: impl FnMut(&str) -> bool) -> bool {
        self.commands.iter().any(|bin| available(bin))
    }
}

#[test]
fn only_claude_accepts_a_trailing_context_suffix() {
    for tool in TOOLS {
        assert_eq!(tool.valid_model("claude-opus-5-6[1m]"), tool.id == "claude");
    }
    for invalid in ["[1m]", "model[1m]extra", "model[1m][1m]", "model[2m]"] {
        assert!(!TOOLS[0].valid_model(invalid));
    }
}

#[test]
fn aliases_and_settings_cover_the_catalog() {
    let found = TOOLS
        .iter()
        .filter(|t| t.detected(|name| name == "agent"))
        .map(|t| t.id)
        .collect::<Vec<_>>();
    assert_eq!(found, ["cursor"]);
    for tool in TOOLS {
        assert!(ids().contains(&tool.id));
        assert!(tool.detected(|name| name == tool.commands[0]));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn claude_install_uses_the_native_installer() {
    let claude = TOOLS.iter().find(|tool| tool.id == "claude").unwrap();
    assert_eq!(
        claude.install(),
        "curl -fsSL https://claude.ai/install.sh | bash"
    );
}
