use crate::{
    domain::{
        agents::{architect::live_architect, name_format::NameFormat, text},
        open_work::owners,
        todo::presence::Roster,
    },
    external::status_file,
};
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Labels(pub(crate) Option<Roster>);

impl Labels {
    pub(crate) fn read(herdr: &str, sources: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        if !sources.into_iter().any(|source| {
            let source = source.as_ref();
            status_file::workspace(source.strip_suffix(".md").unwrap_or(source)).is_some()
        }) {
            return Self::default();
        }
        Self::from_agents(super::live::agents(herdr).as_deref())
    }

    pub(crate) fn from_agents(agents: Option<&[Value]>) -> Self {
        Self(agents.and_then(Self::roster))
    }

    pub(crate) fn roster(agents: &[Value]) -> Option<Roster> {
        if agents
            .iter()
            .any(|row| text(row, "workspace_id").is_empty())
        {
            return None;
        }
        let format = crate::external::settings::name_format();
        let custom = format != NameFormat::default();
        let names = owners::from_agents(agents, &format)?;
        let mut workspaces = std::collections::BTreeMap::new();
        for row in agents.iter().filter(|row| live_architect(row)) {
            let key = status_file::stem(text(row, "workspace_id"))?;
            let title = text(row, "terminal_title_stripped");
            let shown = if custom && format.read(title).is_some() {
                title
            } else {
                text(row, "name")
            };
            let name = crate::domain::todo::follow::printable(shown);
            workspaces.insert(key, name);
        }
        Some(Roster {
            names,
            workspaces,
            format,
        })
    }

    fn label(&self, stem: &str) -> Option<&str> {
        self.0
            .as_ref()?
            .workspaces
            .get(stem)
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    pub(super) fn name<'a>(&'a self, stem: &'a str) -> &'a str {
        self.label(stem).unwrap_or(stem)
    }

    pub(crate) fn heading(&self, source: &str) -> String {
        let label = source.strip_suffix(".md").and_then(|stem| self.label(stem));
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
