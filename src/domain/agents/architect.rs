use super::name_format::NameFormat;
use super::{Error, Result, coordinator, start::valid_pane, text};
use serde_json::Value;

pub(crate) struct Names {
    pub(crate) area: String,
    pub(crate) agent: String,
    pub(crate) session: String,
    format: NameFormat,
}

impl Names {
    pub(crate) fn for_live(self, session: &str, client: &impl super::Herdr) -> Result<Self> {
        let mismatch = || Error::Usage("live architect session does not match area");
        if let Some(area) = self.format.read(session) {
            let live = self.matching(&area);
            if live.is_some() || !self.format.is_bare() {
                return live.ok_or_else(mismatch);
            }
        }
        if session.is_empty() {
            return Err(mismatch());
        }
        let list = client.query(&["agent", "list"])?;
        let rows = list["agents"].as_array().ok_or_else(mismatch)?;
        if rows.iter().any(|row| {
            row["tokens"]["role"] == "architect"
                && row["name"] == self.agent
                && row["terminal_title_stripped"] == session
        }) {
            return Ok(NameFormat::legacy(session)
                .and_then(|area| self.matching(&area))
                .unwrap_or(self));
        }
        Err(mismatch())
    }

    fn matching(&self, area: &str) -> Option<Self> {
        Self::new(area, self.format.clone())
            .ok()
            .filter(|live| live.agent == self.agent)
    }

    pub(crate) fn new(area: &str, format: NameFormat) -> Result<Self> {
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
        let session = format.show(&area);
        Ok(Self {
            area,
            agent,
            session,
            format,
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
            || live_architect(row)
                && ["terminal_title_stripped", "terminal_title", "name"]
                    .map(|key| text(row, key))
                    .into_iter()
                    .filter_map(|title| self.format.read(title))
                    .chain(
                        name.strip_prefix("arch-")
                            .map(str::to_owned)
                            .filter(|_| row["tokens"]["role"] == "architect"),
                    )
                    .any(|area| {
                        Self::new(&area, self.format.clone())
                            .is_ok_and(|names| names.agent == self.agent)
                    })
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
    let role = text(&row["tokens"], "role");
    role == "architect"
        || role.is_empty()
            && ["terminal_title_stripped", "terminal_title", "name"]
                .iter()
                .any(|key| NameFormat::legacy(text(row, key)).is_some())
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

#[test]
fn role_and_legacy_names() {
    for role in ["", "worker"] {
        let worker = serde_json::json!({"name":"Tooling","tokens":{"role":role}});
        assert!(!live_architect(&worker));
    }
    let former = serde_json::json!({"name":"Tooling","tokens":{"role":"worker"},"terminal_title_stripped":"Architect::Tooling"});
    assert!(!live_architect(&former));
    let leader = serde_json::json!({"name":"Tooling","tokens":{"role":"architect"}});
    assert!(live_architect(&leader));
    let legacy = serde_json::json!({"name":"Architect::Tooling"});
    assert!(live_architect(&legacy));
}

#[test]
fn custom_worker_titles_leave_workspace_free() {
    let list =
        serde_json::json!({"agents":[{"workspace_id":"w","terminal_title_stripped":"Auth"}]});
    assert!(check_workspace(&list, "w").is_ok());
}

#[test]
fn worker_title_does_not_reserve_architect_area() {
    let format = NameFormat::parse(">>{name}", "/").unwrap();
    let list = serde_json::json!({"agents":[
        {"name":"coordinator","workspace_id":"a","tokens":{"role":"coordinator"}},
        {"name":"worker","workspace_id":"b","tokens":{"role":"worker"},"terminal_title_stripped":">>Agent/Tooling"}
    ]});
    let names = Names::new("Agent::Tooling", format).unwrap();
    assert_eq!(names.owner(&list).unwrap(), "a");
}
