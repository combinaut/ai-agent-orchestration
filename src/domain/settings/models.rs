use super::{
    Error, Result, Values,
    lists::{self, BLOCKS, TIERS},
    schema::Kind,
    validate::quoted,
};

fn filled(value: &str) -> bool {
    !(value.is_empty() || value.starts_with('<') && value.ends_with('>'))
}

fn configured<'a>(values: &'a Values, key: &str) -> Option<&'a String> {
    values.get(key).filter(|v| filled(v))
}

fn inferred(values: &Values) -> String {
    crate::providers::TOOLS
        .iter()
        .filter(|tool| match tool.launch {
            crate::providers::Launch::Named if tool.models.is_none() => true,
            crate::providers::Launch::Reasoning(_) => true,
            crate::providers::Launch::Scoped if configured(values, "ORCH_PI_MODELS").is_some() => {
                true
            }
            _ => tool
                .models
                .as_ref()
                .is_some_and(|m| m.pair.iter().any(|s| configured(values, s.env).is_some())),
        })
        .map(|t| t.name)
        .collect::<Vec<_>>()
        .join(",")
}

fn sorted(kind: Kind, text: &str) -> Result<String> {
    let providers = lists::PROVIDERS;
    let (choices, label) = if kind == Kind::Tiers {
        (TIERS, "providers.claude (ORCH_CLAUDE_TIERS)")
    } else {
        (providers, "providers.enabled (ORCH_PROVIDERS)")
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
    let enabled = values.get("ORCH_PROVIDERS").map_or("", String::as_str);
    let providers = if enabled.is_empty() {
        inferred(values)
    } else {
        sorted(Kind::Providers, enabled)?
    };
    values.insert("ORCH_PROVIDERS", providers);
    values.insert(
        "ORCH_CLAUDE_TIERS",
        sorted(
            Kind::Tiers,
            values.get("ORCH_CLAUDE_TIERS").map_or("", String::as_str),
        )?,
    );
    values.insert(
        "ORCH_STATUSLINE_BLOCKS",
        blocks(
            values
                .get("ORCH_STATUSLINE_BLOCKS")
                .map_or("", String::as_str),
            warnings,
        ),
    );
    Ok(())
}

pub(super) fn inherit(values: &mut Values) {
    for models in crate::providers::TOOLS
        .iter()
        .filter(|t| t.launch != crate::providers::Launch::Scoped)
        .filter_map(|t| t.models.as_ref())
    {
        let [a, b] = models.pair.each_ref().map(|s| s.env);
        match (configured(values, a), configured(values, b)) {
            (Some(value), None) => {
                values.insert(b, value.clone());
            }
            (None, Some(value)) => {
                values.insert(a, value.clone());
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
        for tool in crate::providers::TOOLS
            .iter()
            .filter(|t| t.launch != crate::providers::Launch::Scoped)
        {
            let Some(model) = &tool.models else { continue };
            let name = tool.name;
            let pair = model.pair.each_ref().map(|s| s.env);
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
