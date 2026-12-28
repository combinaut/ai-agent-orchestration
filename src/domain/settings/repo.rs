use super::{
    Error, Result, Values,
    schema::{Kind, Scope},
    settings, validate,
};
use toml::de::{DeTable, DeValue};

pub(crate) fn repo(label: &str, text: &str, personal: bool) -> Result<Values> {
    let table = DeTable::parse(text).map_err(|e| {
        Error(format!(
            "{label}: invalid TOML: {}",
            super::diagnostic::diagnostic(text, &e)
        ))
    })?;
    let mut values = Values::new();
    for (section, raw) in table.into_inner() {
        let DeValue::Table(fields) = raw.into_inner() else {
            return Err(Error(format!("{label}: {section}: unknown key")));
        };
        fields.into_iter().try_for_each(|(name, v)| {
            let key = format!("{section}.{name}");
            let (env, value) = entry(&key, v.get_ref(), text, personal)
                .map_err(|e| Error(format!("{label}: {key}: {e}")))?;
            values.insert(env, value);
            Ok::<_, Error>(())
        })?;
    }
    Ok(values)
}
fn entry(
    key: &str,
    v: &DeValue<'_>,
    text: &str,
    personal: bool,
) -> std::result::Result<(&'static str, String), String> {
    let Some(setting) = settings().find(|s| s.key == key) else {
        let scope = if personal {
            Scope::Personal
        } else {
            Scope::Repo
        };
        return Err(super::unknown_key(key, scope));
    };
    if setting.scope == Scope::Global {
        return Err("is a global setting".into());
    }
    if setting.scope == Scope::Personal && !personal {
        return Err("not read from a committed file; set it in .orchestration.local.toml".into());
    }
    let value = if setting.kind == Kind::Rules {
        if !matches!(v,DeValue::Array(a) if a.iter().all(|item|matches!(item.get_ref(),DeValue::Table(_))))
        {
            return Err("must be an array of tables".into());
        }
        let table = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
        serde_json::to_string(&table["legacy"]["rules"]).map_err(|e| e.to_string())?
    } else {
        validate::value(setting, v, "")?
    };
    Ok((setting.env, value))
}

pub(crate) fn resolved_repo(
    layers: Vec<(String, Values)>,
    env: &Values,
    warnings: &mut Vec<String>,
) -> Values {
    let mut values: Values = settings()
        .filter(|s| s.scope != Scope::Global)
        .map(|s| (s.env, s.default.into()))
        .collect();
    let mut source = super::Layer {
        label: String::new(),
        values: Values::new(),
    };
    for (label, layer) in layers {
        if layer.contains_key("ORCH_REVIEW_FINALIZE_COMMANDS") {
            source.label = label;
            source.values = layer.clone();
        }
        values.extend(layer);
    }
    for (name, value) in &mut values {
        if let Some(exported) = env.get(name) {
            value.clone_from(exported);
        }
    }
    super::warn_finalize(&values, env, &source, warnings);
    values
}

#[test]
fn attribution_trailer_is_rejected_in_repo_files() {
    let text = "[review]\nattribution_trailer = false\n";
    for personal in [false, true] {
        let error = repo(".orchestration.toml", text, personal)
            .unwrap_err()
            .to_string();
        assert!(error.contains("is a global setting"), "{error}");
    }
    let layer = super::Layer::parse("settings".into(), text, "/home/test", &mut vec![]).unwrap();
    let values = super::resolve("/home/test", &Values::new(), &layer);
    assert_eq!(values["ORCH_REVIEW_ATTRIBUTION_TRAILER"], "0");
}
