use crate::{
    domain::agents::{Herdr, architect::live_architect, name_format::NameFormat, text},
    external::{agents::Client, status_file},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Labels(BTreeMap<String, String>);

impl Labels {
    pub(crate) fn read(herdr: &str, sources: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        if !sources.into_iter().any(|source| {
            let source = source.as_ref();
            status_file::workspace(source.strip_suffix(".md").unwrap_or(source)).is_some()
        }) {
            return Self::default();
        }
        let client = Client::with_bin(
            herdr.to_owned(),
            Some(Instant::now() + Duration::from_millis(500)),
        );
        let Ok(result) = client.query(&["agent", "list"]) else {
            return Self::default();
        };
        let format = crate::external::settings::name_format();
        let custom = format != NameFormat::default();
        Self(
            result["agents"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|row| live_architect(row))
                .filter_map(|row| {
                    let key = status_file::stem(text(row, "workspace_id"))?;
                    let title = text(row, "terminal_title_stripped");
                    let shown = if custom && format.read(title).is_some() {
                        title
                    } else {
                        text(row, "name")
                    };
                    let name = crate::domain::todo::follow::printable(shown);
                    (!name.is_empty()).then_some((key, name))
                })
                .collect(),
        )
    }

    pub(super) fn name<'a>(&'a self, stem: &'a str) -> &'a str {
        self.0.get(stem).map_or(stem, String::as_str)
    }

    pub(crate) fn heading(&self, source: &str) -> String {
        let label = source.strip_suffix(".md").and_then(|stem| self.0.get(stem));
        let title = label.map_or_else(
            || source.to_owned(),
            |name| crate::domain::todo::follow::labeled_heading(name, source),
        );
        format!("## {title}")
    }

    pub(super) fn markdown(&self, text: &str) -> String {
        let mut output = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            if let Some(source) = line
                .strip_prefix("## ")
                .and_then(|rest| rest.strip_suffix('\n'))
            {
                output.push_str(&self.heading(source));
                output.push('\n');
            } else {
                output.push_str(line);
            }
        }
        output
    }
}
