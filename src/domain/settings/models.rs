use super::{
    Error, Result, Values,
    lists::{self, BLOCKS, TIERS},
    schema::Kind,
    validate::quoted,
};

fn filled(value: &str) -> bool {
    !(value.is_empty() || value.starts_with('<') && value.ends_with('>'))
}

fn inferred(values: &Values) -> String {
    crate::providers::TOOLS
        .iter()
        .filter(|tool| match tool.launch {
            crate::providers::Launch::Named | crate::providers::Launch::Reasoning(_) => true,
            crate::providers::Launch::Scoped if filled(&values["ORCH_PI_MODELS"]) => true,
            _ => tool
                .models
                .is_some_and(|keys| keys.iter().any(|key| filled(&values[key]))),
        })
        .map(|t| t.name)
        .collect::<Vec<_>>()
        .join(",")
}

fn sorted(kind: Kind, text: &str) -> Result<String> {
    let providers = lists::providers();
    let (choices, label) = if kind == Kind::Tiers {
        (TIERS, "providers.claude (ORCH_CLAUDE_TIERS)")
    } else {
        (&providers[..], "providers.enabled (ORCH_PROVIDERS)")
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
    for [a, b] in crate::providers::TOOLS
        .iter()
        .filter(|t| t.launch != crate::providers::Launch::Scoped)
        .filter_map(|t| t.models)
    {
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
    Ok(())
}
