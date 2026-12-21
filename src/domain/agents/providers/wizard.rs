pub(crate) struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub commands: &'static [&'static str],
    pub local: bool,
    settings_order: usize,
    pub models: [&'static str; 2],
    pub defaults: [&'static str; 2],
}

pub(crate) const TOOLS: &[Tool] = &[
    Tool {
        id: "claude",
        name: "Claude Code",
        commands: &["claude"],
        local: false,
        settings_order: 0,
        models: ["models.coordinator", "models.architect"],
        defaults: ["claude-opus-5-5"; 2],
    },
    Tool {
        id: "codex",
        name: "Codex",
        commands: &["codex"],
        local: false,
        settings_order: 1,
        models: ["models.codex_worker", "models.codex_smart"],
        defaults: ["gpt-5.6-terra", "gpt-6.1-sol"],
    },
    Tool {
        id: "gemini",
        name: "Gemini (agy)",
        commands: &["agy"],
        local: false,
        settings_order: 4,
        models: ["models.gemini_worker", "models.gemini_smart"],
        defaults: ["gemini-4-neon-medium", "gemini-4-neon-high"],
    },
    Tool {
        id: "cursor",
        name: "Cursor",
        commands: &["cursor-agent", "agent"],
        local: false,
        settings_order: 3,
        models: ["models.cursor_worker", "models.cursor_smart"],
        defaults: ["grok-4.7-medium", "grok-4.7-high"],
    },
    Tool {
        id: "pi",
        name: "pi",
        commands: &["pi"],
        local: true,
        settings_order: 2,
        models: ["models.pi_worker", "models.pi_smart"],
        defaults: [""; 2],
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
    pub(crate) fn detected(&self, mut available: impl FnMut(&str) -> bool) -> bool {
        self.commands.iter().any(|bin| available(bin))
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
