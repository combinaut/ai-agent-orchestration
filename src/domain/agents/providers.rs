pub(crate) struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub command: &'static str,
    pub models: [&'static str; 2],
    pub defaults: [&'static str; 2],
}

pub(crate) const TOOLS: [Tool; 5] = [
    Tool {
        id: "claude",
        name: "Claude Code",
        command: "claude",
        models: ["models.coordinator", "models.architect"],
        defaults: ["claude-opus-5-5"; 2],
    },
    Tool {
        id: "codex",
        name: "Codex",
        command: "codex",
        models: ["models.codex_worker", "models.codex_smart"],
        defaults: ["gpt-5.6-terra", "gpt-6.1-sol"],
    },
    Tool {
        id: "gemini",
        name: "Gemini (agy)",
        command: "agy",
        models: ["models.gemini_worker", "models.gemini_smart"],
        defaults: ["gemini-4-neon-medium", "gemini-4-neon-high"],
    },
    Tool {
        id: "cursor",
        name: "Cursor",
        command: "cursor-agent",
        models: ["models.cursor_worker", "models.cursor_smart"],
        defaults: ["grok-4.7-medium", "grok-4.7-high"],
    },
    Tool {
        id: "pi",
        name: "pi",
        command: "pi",
        models: ["models.pi_worker", "models.pi_smart"],
        defaults: [""; 2],
    },
];
