use crate::domain::settings::{Error, Result, Values};

const FORMAT: &str = "ORCH_ARCHITECT_NAME_FORMAT";
const SEPARATOR: &str = "ORCH_ARCHITECT_NAME_SEPARATOR";
const DEFAULT: &str = "Architect::{name}";
const PREFIX: &str = "Architect::";
const MISSING: &str = "Needs {name}, or all architects get the same name";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NameFormat {
    prefix: String,
    suffix: String,
    separator: String,
}

impl Default for NameFormat {
    fn default() -> Self {
        Self {
            prefix: PREFIX.into(),
            suffix: String::new(),
            separator: "::".into(),
        }
    }
}

impl NameFormat {
    pub(crate) fn parse(format: &str, separator: &str) -> Result<Self> {
        let (prefix, suffix) = format
            .split_once("{name}")
            .ok_or_else(|| Error(MISSING.into()))?;
        if suffix.contains("{name}") {
            return Err(Error("Use {name} once".into()));
        }
        if format.contains(char::is_control) || separator.contains(char::is_control) {
            return Err(Error("Use printable characters".into()));
        }
        if separator.is_empty() {
            return Err(Error("Name separator cannot be empty".into()));
        }
        if separator.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error("Name separator can occur inside a name part".into()));
        }
        Ok(Self {
            prefix: prefix.into(),
            suffix: suffix.into(),
            separator: separator.into(),
        })
    }

    pub(crate) fn settings(values: &Values) -> Result<Self> {
        Self::parse(
            values.get(FORMAT).map_or(DEFAULT, String::as_str),
            values.get(SEPARATOR).map_or("::", String::as_str),
        )
    }

    pub(crate) fn show(&self, name: &str) -> String {
        format!(
            "{}{}{}",
            self.prefix,
            name.replace("::", &self.separator),
            self.suffix
        )
    }

    fn decode(&self, shown: &str) -> Option<String> {
        let body = shown
            .strip_prefix(&self.prefix)?
            .strip_suffix(&self.suffix)?;
        if !body
            .split(&self.separator)
            .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric()))
        {
            return None;
        }
        Some(body.replace(&self.separator, "::"))
    }

    pub(crate) fn legacy_body(shown: &str) -> Option<&str> {
        shown.strip_prefix(PREFIX)
    }

    pub(crate) fn legacy(shown: &str) -> Option<String> {
        let default = Self::default();
        let body = Self::legacy_body(shown)?;
        let canonical = body.replace(['-', '_'], "::");
        default.decode(&default.show(&canonical))
    }

    pub(crate) fn is_bare(&self) -> bool {
        self.prefix.is_empty() && self.suffix.is_empty()
    }

    pub(crate) fn read(&self, shown: &str) -> Option<String> {
        self.decode(shown).or_else(|| Self::legacy(shown))
    }

    pub(crate) fn identify(&self, shown: &str) -> Option<String> {
        if matches!(shown, "Coordinator" | "PR::Reviewer") {
            return None;
        }
        if self.is_bare() {
            return Self::legacy(shown);
        }
        self.read(shown)
    }
}

#[test]
fn round_trips() {
    let long = format!("{}{{name}}", "前".repeat(5000));
    for (template, separator, shown) in [
        (DEFAULT, "::", "Architect::Agent::Tooling"),
        ("{name}", "::", "Agent::Tooling"),
        ("A::{name}", "::", "A::Agent::Tooling"),
        (">>{name}", "/", ">>Agent/Tooling"),
        ("A.{name}", ".", "A.Agent.Tooling"),
        ("【{name}】", "・", "【Agent・Tooling】"),
    ] {
        let format = NameFormat::parse(template, separator).unwrap();
        assert_eq!(format.show("Agent::Tooling"), shown);
        assert_eq!(format.read(shown).unwrap(), "Agent::Tooling");
        if !format.is_bare() {
            assert_eq!(
                format.read("Architect::Agent::Tooling").unwrap(),
                "Agent::Tooling"
            );
        }
    }
    let format = NameFormat::parse(&long, "/").unwrap();
    assert_eq!(
        format.read(&format.show("Agent::Tooling")).unwrap(),
        "Agent::Tooling"
    );
}

#[test]
fn bare_area_keeps_architect_component() {
    let format = NameFormat::parse("{name}", "::").unwrap();
    let area = "Architect::Tooling";
    assert_eq!(format.read(&format.show(area)).unwrap(), area);
}

#[test]
fn invalid_formats() {
    for (format, separator, message) in [
        ("A", "::", MISSING),
        ("{name}", "", "Name separator cannot be empty"),
        (
            "{name}",
            "oo",
            "Name separator can occur inside a name part",
        ),
        ("{name}{name}", "/", "Use {name} once"),
        ("\n{name}", "/", "Use printable characters"),
        ("{name}", "\t", "Use printable characters"),
    ] {
        assert_eq!(NameFormat::parse(format, separator).unwrap_err().0, message);
    }
}

#[test]
fn rejects_malformed_names_and_reserved_labels() {
    let format = NameFormat::parse(">{name}!", "/").unwrap();
    for title in [
        ">Agent//Tooling!",
        ">Agent/Tooling status!",
        ">Agent/Tooling",
        "Agent/Tooling!",
    ] {
        assert_eq!(format.read(title), None);
    }
    let format = NameFormat::parse("PR::{name}", "::").unwrap();
    assert_eq!(format.identify("PR::Reviewer"), None);
    let format = NameFormat::parse("Co{name}", "::").unwrap();
    assert_eq!(format.identify("Coordinator"), None);
}

#[test]
fn bare_worker_name_needs_role() {
    let format = NameFormat::parse("{name}", "::").unwrap();
    assert_eq!(format.identify("Tooling"), None);
    assert_eq!(format.identify("Architect::Tooling").unwrap(), "Tooling");
}
