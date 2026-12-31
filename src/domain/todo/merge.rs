use super::status::{Item, Scan, Source};
use super::truthy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct State {
    #[serde(skip_serializing_if = "super::review::Review::empty")]
    pub(crate) review: super::review::Review,
    #[serde(flatten)]
    pub(crate) presence: super::presence::Presence,
    pub(crate) first_seen: BTreeMap<String, serde_json::Number>,
    pub(crate) items: BTreeMap<String, Item>,
    pub(crate) parked_sources: BTreeSet<String>,
    pub(crate) dismissed: BTreeSet<String>,
    links: BTreeMap<String, Value>,
    closed_links: BTreeMap<String, String>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
pub(crate) struct Pending {
    item_id: String,
    generation: Option<f64>,
    #[serde(default)]
    discarded: Value,
}

impl State {
    pub(crate) fn recover(bytes: &[u8]) -> Self {
        let Ok(mut fields) = serde_json::from_slice::<BTreeMap<String, Value>>(bytes) else {
            return Self::default();
        };
        Self {
            review: field(fields.remove("review")),
            presence: super::presence::Presence {
                absent_since: field(fields.remove("absent_since")),
                inactive_sources: field(fields.remove("inactive_sources")),
            },
            first_seen: field(fields.remove("first_seen")),
            items: field(fields.remove("items")),
            parked_sources: field(fields.remove("parked_sources")),
            dismissed: field(fields.remove("dismissed")),
            links: field(fields.remove("links")),
            closed_links: field(fields.remove("closed_links")),
            extra: fields,
        }
    }

    fn current(&mut self, scan: Scan) -> Vec<Item> {
        let mut current = Vec::new();
        let mut retain = BTreeSet::new();
        let outage = scan.is_none();
        if let Some(sources) = scan {
            self.parked_sources
                .retain(|s| matches!(sources.get(s), Some(Source::Unreadable)));
            for (name, source) in sources {
                self.add_source(name, source, &mut current, &mut retain);
            }
        }
        current.extend(
            self.items
                .values()
                .filter(|i| !i.later && (outage || retain.contains(&i.source)))
                .cloned(),
        );
        current
    }

    fn add_source(
        &mut self,
        name: String,
        source: Source,
        current: &mut Vec<Item>,
        retain: &mut BTreeSet<String>,
    ) {
        match source {
            Source::Read(items) => current.extend(items),
            Source::Unreadable => {
                retain.insert(name);
            }
            Source::Parked => {
                self.parked_sources.insert(name.clone());
                retain.insert(name);
            }
        }
    }

    pub(crate) fn merge(
        &mut self,
        scan: Scan,
        pending: impl Iterator<Item = Pending>,
        now: f64,
    ) -> String {
        let mut current = self.current(scan);
        for item in &mut current {
            item.extra.remove("age");
        }
        self.items = current
            .iter()
            .map(|item| (item.id.clone(), item.clone()))
            .collect();
        self.first_seen.retain(|id, _| self.items.contains_key(id));
        for item in &current {
            self.first_seen
                .entry(item.id.clone())
                .or_insert_with(|| serde_json::Number::from_f64(now).unwrap_or_else(|| 0.into()));
        }
        self.dismissed.extend(
            pending
                .filter(|p| self.matches(p))
                .map(|p| p.item_id)
                .collect::<Vec<_>>(),
        );
        self.dismissed.retain(|id| self.items.contains_key(id));
        self.review
            .retain(|id| self.items.contains_key(id) && !self.dismissed.contains(id));
        self.closed_links
            .retain(|id, _| self.dismissed.contains(id));
        let urls = current
            .iter()
            .filter_map(|i| super::target::link(&i.text))
            .collect::<BTreeSet<_>>();
        self.links.retain(|url, _| urls.contains(url));
        self.render(&current, now)
    }

    fn matches(&self, p: &Pending) -> bool {
        !truthy(&p.discarded)
            && p.generation.is_none_or(|g| {
                self.first_seen
                    .get(&p.item_id)
                    .and_then(serde_json::Number::as_f64)
                    == Some(g)
            })
    }

    fn render(&self, current: &[Item], now: f64) -> String {
        let mut out = String::new();
        let mut source = None;
        for item in current {
            if self.dismissed.contains(&item.id)
                || self.parked_sources.contains(&item.source)
                || !self.presence.visible_wait(&item.source, &item.text)
                || !self.review.visible(&item.id)
            {
                continue;
            }
            if source != Some(&item.source) {
                source = Some(&item.source);
                out.extend(["\n## ", &item.source, "\n"]);
            }
            let elapsed = now - self.first_seen[&item.id].as_f64().unwrap_or(now);
            out.extend(["- [", &age(elapsed), "] ", &item.text, "\n"]);
        }
        if out.is_empty() {
            return "Nothing waits on you.\n".into();
        }
        out
    }
}

fn field<T: serde::de::DeserializeOwned + Default>(value: Option<Value>) -> T {
    value
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

pub(crate) fn age(seconds: f64) -> String {
    let (unit, suffix) = match seconds {
        ..60.0 => return "now".into(),
        ..3600.0 => (60.0, "m"),
        ..86400.0 => (3600.0, "h"),
        _ => (86400.0, "d"),
    };
    format!("{:.0}{suffix}", (seconds / unit).floor())
}

impl State {
    pub(crate) fn restore(&mut self, id: &str, generation: &Value) {
        if generation.is_null()
            || self.first_seen.get(id).and_then(serde_json::Number::as_f64) == generation.as_f64()
        {
            self.dismissed.remove(id);
        }
    }
}
