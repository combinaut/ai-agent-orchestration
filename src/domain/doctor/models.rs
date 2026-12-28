use super::{Change, Finding, Values, filled, model_keys};
use crate::domain::settings::Kind;
use regex::Regex;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Catalog {
    pub(crate) ids: Vec<String>,
    pub(crate) upgrades: BTreeMap<String, String>,
}
fn generation(re: &Regex, model: &str) -> (String, Vec<u64>) {
    let model = model
        .rsplit_once('-')
        .filter(|(_, date)| date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()))
        .map_or(model, |(base, _)| base);
    let Some(m) = re.captures(model).and_then(|c| c.get(1)) else {
        return (model.into(), vec![]);
    };
    let mut shape = model.to_owned();
    shape.replace_range(m.range(), "#");
    (
        shape,
        m.as_str()
            .split(['.', '-'])
            .filter_map(|s| s.parse().ok())
            .collect(),
    )
}
fn generations() -> Option<Regex> {
    Regex::new(r"(?:^|[^a-z0-9])([0-9]+(?:[.-][0-9]+)*)(?:$|[^a-z0-9])").ok()
}
impl Catalog {
    fn successor(&self, re: &Regex, current: &str) -> Option<(&str, &'static str)> {
        if let Some(pick) = self.upgrades.get(current).filter(|p| self.ids.contains(*p)) {
            return Some((pick, "the CLI names this successor"));
        }
        let (shape, version) = generation(re, current);
        self.ids
            .iter()
            .map(|id| (id, generation(re, id)))
            .filter(|(_, (key, v))| *key == shape && *v > version)
            .max_by(|a, b| a.1.1.cmp(&b.1.1))
            .map(|(id, _)| (id.as_str(), "newer listed generation in the same tier"))
    }
    pub(crate) fn advise(
        &mut self,
        family: &str,
        values: &Values,
        exports: &Values,
    ) -> Option<Finding> {
        let re = Regex::new(r"^[a-zA-Z0-9][a-zA-Z0-9_./:-]{0,95}$").ok()?;
        self.ids.retain(|id| re.is_match(id));
        if self.ids.is_empty() {
            return None;
        }
        let mut result = Finding::good("Configured models match the CLI catalog.");
        let mut issues = vec![];
        for s in model_keys(family) {
            let destination = if exports.contains_key(s.env) {
                Some(format!("in the {} environment override", s.env))
            } else if s.kind != Kind::Text {
                Some("on the Models page".into())
            } else {
                None
            };
            for_current(
                self,
                s.key,
                &values[s.env],
                destination.as_deref(),
                &mut issues,
                &mut result,
            );
        }
        if !issues.is_empty() {
            result.ok = false;
            result.message = issues.join(" ");
        }
        Some(result)
    }
}
#[test]
fn preserves_tier() {
    let catalog = Catalog {
        ids: vec!["claude-opus-5-6".into(), "claude-sonnet-5-6".into()],
        ..Catalog::default()
    };
    let re = generations().unwrap();
    for (current, latest) in [
        ("claude-opus-5-5-20261010", "claude-opus-5-6"),
        ("claude-sonnet-5-5", "claude-sonnet-5-6"),
    ] {
        assert_eq!(catalog.successor(&re, current).unwrap().0, latest);
        assert!(catalog.successor(&re, latest).is_none());
    }
}

fn for_current(
    catalog: &Catalog,
    key: &'static str,
    raw: &str,
    destination: Option<&str>,
    issues: &mut Vec<String>,
    result: &mut Finding,
) {
    let Some(re) = generations() else { return };
    for current in raw.split(',').filter(|v| filled(v)) {
        let Some((model, reason)) = catalog.successor(&re, current) else {
            missing(catalog, current, key, destination, issues, result);
            continue;
        };
        if let Some(place) = destination {
            let step = format!("Set {key} to {model} {place}.");
            issues.push(step.clone());
            result.needs_you.push(step);
        } else {
            issues.push(format!("{key} → {model} ({reason})."));
            result.changes.push(Change {
                key,
                current: current.into(),
                model: model.into(),
            });
        }
    }
}

fn missing(
    catalog: &Catalog,
    current: &str,
    key: &str,
    destination: Option<&str>,
    issues: &mut Vec<String>,
    result: &mut Finding,
) {
    if !catalog.ids.iter().any(|v| v == current) {
        let place = destination.unwrap_or("on the Models page");
        let step =
            format!("{key} is absent from the catalog. Choose a listed model for {key} {place}.");
        issues.push(step.clone());
        result.needs_you.push(step);
    }
}
