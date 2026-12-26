use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

pub(super) static AGE: LazyLock<Result<Regex, regex::Error>> =
    LazyLock::new(|| Regex::new(r"^\[(?:now|[0-9]+[mhd])\] | \[(?:now|[0-9]+[mhd])\]$"));

/// A generated wait with the age removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait<'a> {
    /// Status filename without the Markdown extension.
    pub owner: &'a str,
    /// Original text including choices and target.
    pub text: &'a str,
}

impl Wait<'_> {
    fn key(self) -> String {
        format!("{}\0{}", self.owner, self.text)
    }

    /// The final jump destination.
    #[must_use]
    pub fn target(&self) -> Option<&str> {
        self.text
            .rsplit_once(" -> ")
            .map(|(_, target)| target.trim())
            .filter(|s| !s.is_empty())
    }

    /// GitHub target eligible for automatic dismissal.
    #[must_use]
    pub fn link(&self) -> Option<String> {
        super::target::link(self.text)
    }
}

/// Reads Markdown rows with prefix or suffix age tags.
pub fn waits(markdown: &str) -> impl Iterator<Item = Wait<'_>> {
    entries(markdown).map(|(source, _, text, _)| Wait {
        owner: source.strip_suffix(".md").unwrap_or(source),
        text,
    })
}

pub(super) fn entries(markdown: &str) -> impl Iterator<Item = (&str, &str, &str, Option<&str>)> {
    let mut owner = "";
    super::status::lines(markdown).filter_map(move |line| {
        if let Some(name) = line.strip_prefix("## ") {
            owner = name;
            return None;
        }
        let body = line.strip_prefix("- ")?;
        let (text, age) = match AGE.as_ref().ok()?.find(body) {
            Some(tag) if tag.start() == 0 => (&body[tag.end()..], Some(tag.as_str().trim())),
            Some(tag) => (&body[..tag.start()], Some(tag.as_str().trim())),
            None => (body, None),
        };
        let source = owner
            .rsplit_once(" <!-- ")
            .and_then(|(_, marker)| marker.strip_suffix(" -->"))
            .filter(|name| is_workspace_file(name))
            .unwrap_or(owner);
        (!source.is_empty()).then_some((source, owner, text, age))
    })
}

fn is_workspace_file(name: &str) -> bool {
    name.strip_prefix("workspace-")
        .and_then(|id| id.strip_suffix(".md"))
        .is_some_and(|id| {
            !id.is_empty()
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
}

/// Persistent view state in user-todo-state.json.
#[derive(Serialize, Deserialize, Default)]
#[serde(from = "Saved")]
pub struct Hidden {
    dismissed: BTreeSet<String>,
    later: BTreeMap<String, f64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Saved {
    dismissed: BTreeSet<String>,
    ignored: BTreeSet<String>,
    later: BTreeMap<String, f64>,
}

impl From<Saved> for Hidden {
    fn from(mut saved: Saved) -> Self {
        saved.dismissed.append(&mut saved.ignored);
        Self {
            dismissed: saved.dismissed,
            later: saved.later,
        }
    }
}

/// Visibility at a supplied wall-clock time.
#[derive(Debug, PartialEq)]
pub enum Visibility {
    /// Normal open wait.
    Open,
    /// Permanently hidden for this owner and text.
    Dismissed,
    /// Hidden until this epoch timestamp.
    Later(f64),
    /// Reminder has expired.
    Due,
}

impl Hidden {
    /// Reads the current dismissal and reminder without modifying either.
    #[must_use]
    pub fn visibility(&self, wait: Wait<'_>, now: f64) -> Visibility {
        let key = wait.key();
        if self.dismissed.contains(&key) {
            return Visibility::Dismissed;
        }
        match self.later.get(&key) {
            Some(&until) if now < until => Visibility::Later(until),
            Some(_) => Visibility::Due,
            None => Visibility::Open,
        }
    }

    /// Hides the wait and removes any reminder.
    pub fn dismiss(&mut self, wait: Wait<'_>) {
        self.dismissed.insert(wait.key());
        self.later.remove(&wait.key());
    }

    /// Schedules or cancels a reminder.
    pub fn remind(&mut self, wait: Wait<'_>, until: Option<f64>) {
        if let Some(time) = until {
            self.later.insert(wait.key(), time);
        } else {
            self.later.remove(&wait.key());
        }
    }

    /// Clears a due reminder after rechecking the latest saved state.
    pub fn expire(&mut self, wait: Wait<'_>, now: f64) -> bool {
        if self.visibility(wait, now) != Visibility::Due {
            return false;
        }
        self.remind(wait, None);
        true
    }
}

pub(crate) fn labeled_heading(name: &str, source: &str) -> String {
    format!("{name} <!-- {source} -->")
}

pub(crate) fn visible_heading<'a>(heading: &'a str, source: &str) -> &'a str {
    heading
        .rsplit_once(" <!-- ")
        .filter(|(_, marker)| marker.strip_suffix(" -->") == Some(source))
        .map_or(heading, |(name, _)| name)
}
