use super::{Error, Result, coordinator, start::valid_pane, text};
use serde_json::Value;

pub(crate) struct Names {
    pub(crate) area: String,
    pub(crate) agent: String,
    pub(crate) session: String,
}

impl Names {
    pub(crate) fn for_live(area: &str, session: String) -> Result<Self> {
        let mut names = Self::new(area)?;
        let matches = session
            .strip_prefix("Architect::")
            .and_then(|area| Self::new(area).ok())
            .is_some_and(|live| live.agent == names.agent);
        if !matches {
            return Err(Error::Usage("live architect session does not match area"));
        }
        names.session = session;
        Ok(names)
    }

    pub(crate) fn new(area: &str) -> Result<Self> {
        let invalid = || {
            Error::Usage(
                "area must form a Herdr name of up to 32 characters starting with a letter",
            )
        };
        let parts = area
            .replace("::", "-")
            .split(['-', '_', ' '])
            .filter(|part| !part.is_empty())
            .map(part_name)
            .collect::<Result<Vec<_>>>()?;
        let agent = parts.join("-").to_ascii_lowercase();
        if agent.len() > 32 || !agent.as_bytes().first().is_some_and(u8::is_ascii_lowercase) {
            return Err(invalid());
        }
        let area = parts.join("::");
        let session = format!("Architect::{area}");
        Ok(Self {
            area,
            agent,
            session,
        })
    }

    pub(crate) fn owner<'a>(&self, list: &'a Value) -> Result<&'a str> {
        let agents = list["agents"]
            .as_array()
            .ok_or(Error::Invalid("invalid Herdr agent list"))?;
        if let Some(row) = agents.iter().find(|row| self.conflicts(row)) {
            return Err(Error::Refused(format!(
                "{} is already in use in pane {}",
                self.session,
                text(row, "pane_id")
            )));
        }
        agents
            .iter()
            .find(|row| coordinator::coordinator(row))
            .map(|row| text(row, "workspace_id"))
            .filter(|id| valid_pane(id))
            .ok_or(Error::Unavailable("no live Coordinator workspace"))
    }

    fn conflicts(&self, row: &Value) -> bool {
        let name = text(row, "name");
        name == self.agent
            || ["terminal_title_stripped", "terminal_title", "name"]
                .map(|key| text(row, key))
                .into_iter()
                .filter_map(|title| title.strip_prefix("Architect::"))
                .chain(
                    name.strip_prefix("arch-")
                        .filter(|_| row["tokens"]["role"] == "architect"),
                )
                .any(|area| Self::new(area).is_ok_and(|names| names.agent == self.agent))
    }
}

pub(crate) fn check_workspace(list: &Value, space: &str) -> Result<()> {
    let occupied = list["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| row["workspace_id"] == space && live_architect(row));
    if let Some(row) = occupied {
        return Err(Error::Refused(format!(
            "workspace {space} already has an architect in pane {}",
            text(row, "pane_id")
        )));
    }
    Ok(())
}

pub(crate) fn live_architect(row: &Value) -> bool {
    row["tokens"]["role"] == "architect"
        || ["terminal_title_stripped", "terminal_title", "name"]
            .iter()
            .any(|key| text(row, key).starts_with("Architect::"))
}

fn part_name(part: &str) -> Result<String> {
    if !part.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Err(Error::Usage(
            "area parts must contain only ASCII letters and digits",
        ));
    }
    if part.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return Ok(part.into());
    }
    let mut name = part.to_owned();
    name[..1].make_ascii_uppercase();
    Ok(name)
}
