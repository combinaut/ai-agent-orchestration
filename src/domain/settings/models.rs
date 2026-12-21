use super::{
    Error, Result, Values,
    lists::{self, BLOCKS, PROVIDERS, TIERS},
    schema::Kind,
    validate::quoted,
};

const CODEX: [&str; 2] = ["ORCH_CODEX_WORKER_MODEL", "ORCH_CODEX_SMART_MODEL"];
const CURSOR: [&str; 2] = ["ORCH_CURSOR_WORKER_MODEL", "ORCH_CURSOR_SMART_MODEL"];
const GEMINI: [&str; 2] = ["ORCH_GEMINI_WORKER_MODEL", "ORCH_GEMINI_SMART_MODEL"];
const PI: [&str; 3] = [
    "ORCH_PI_WORKER_MODEL",
    "ORCH_PI_SMART_MODEL",
    "ORCH_PI_MODELS",
];

fn filled(value: &str) -> bool {
    !(value.is_empty() || value.starts_with('<') && value.ends_with('>'))
}

fn inferred(values: &Values) -> String {
    let mut providers = vec!["claude", "codex"];
    for (name, keys) in [
        ("pi", &PI[..]),
        ("cursor", &CURSOR[..]),
        ("gemini", &GEMINI[..]),
    ] {
        if keys.iter().any(|key| filled(&values[key])) {
            providers.push(name);
        }
    }
    providers.join(",")
}

fn sorted(kind: Kind, text: &str) -> Result<String> {
    let (choices, label) = if kind == Kind::Tiers {
        (TIERS, "providers.claude (ORCH_CLAUDE_TIERS)")
    } else {
        (PROVIDERS, "providers.enabled (ORCH_PROVIDERS)")
    };
    let items: Vec<_> = if text.is_empty() {
        Vec::new()
    } else {
        text.split(',').collect()
    };
    lists::check(kind, &items).map_err(|e| Error(format!("{label}: {e}")))?;
    Ok(choices
        .iter()
        .copied()
        .filter(|v| items.contains(v))
        .collect::<Vec<_>>()
        .join(","))
}

fn blocks(text: &str, warnings: &mut Vec<String>) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut known = Vec::new();
    let mut unknown = Vec::new();
    for name in text.split(',') {
        let names = if BLOCKS.contains(&name) {
            &mut known
        } else {
            &mut unknown
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if !unknown.is_empty() {
        let entries = unknown
            .into_iter()
            .map(quoted)
            .collect::<Vec<_>>()
            .join(", ");
        warnings.push(format!(
            "statusline.blocks (ORCH_STATUSLINE_BLOCKS): ignoring unknown entries {entries}"
        ));
    }
    known.join(",")
}

pub(super) fn normalize(values: &mut Values, warnings: &mut Vec<String>) -> Result<()> {
    let enabled = &values["ORCH_PROVIDERS"];
    let providers = if enabled.is_empty() {
        inferred(values)
    } else {
        sorted(Kind::Providers, enabled)?
    };
    values.insert("ORCH_PROVIDERS", providers);
    values.insert(
        "ORCH_CLAUDE_TIERS",
        sorted(Kind::Tiers, &values["ORCH_CLAUDE_TIERS"])?,
    );
    values.insert(
        "ORCH_STATUSLINE_BLOCKS",
        blocks(&values["ORCH_STATUSLINE_BLOCKS"], warnings),
    );
    Ok(())
}
pub(super) fn inherit(values: &mut Values) {
    for [a, b] in [CODEX, CURSOR, GEMINI] {
        match (filled(&values[a]), filled(&values[b])) {
            (true, false) => {
                values.insert(b, values[a].clone());
            }
            (false, true) => {
                values.insert(a, values[b].clone());
            }
            _ => (),
        }
    }
}

impl super::edit::Draft {
    fn shown(&self) -> Values {
        super::settings()
            .filter(|s| s.global())
            .map(|s| (s.env, self.value(s).to_owned()))
            .collect()
    }

    pub(crate) fn enabled(&self) -> String {
        let values = self.shown();
        if values["ORCH_PROVIDERS"].is_empty() {
            inferred(&values)
        } else {
            values["ORCH_PROVIDERS"].clone()
        }
    }

    pub(crate) fn missing_model_keys(&self) -> Vec<&'static str> {
        let values = self.shown();
        let mut missing: Vec<_> = ["ORCH_COORDINATOR_MODEL", "ORCH_ARCHITECT_MODEL"]
            .into_iter()
            .filter(|key| !filled(&values[key]))
            .collect();
        let providers = self.enabled();
        for (name, pair) in [("codex", CODEX), ("cursor", CURSOR), ("gemini", GEMINI)] {
            if providers.split(',').any(|p| p == name)
                && !pair.iter().any(|key| filled(&values[key]))
            {
                missing.extend(pair);
            }
        }
        missing
    }

    pub(crate) fn missing_models(&self) -> String {
        let missing = self.missing_model_keys();
        if missing.is_empty() {
            String::new()
        } else {
            format!("Still to set {}", missing.join(" "))
        }
    }
}
