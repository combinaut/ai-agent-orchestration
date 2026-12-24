use super::Error;
use serde_json::Value;
use std::path::PathBuf;

/// Question operation.
pub enum Action {
    /// Display a file.
    Open(PathBuf),
    /// Hide the screen.
    Hide,
    /// Close the question.
    Close,
}

/// Validated question arguments.
pub struct Request {
    /// Question identifier.
    pub slug: String,
    /// Requested operation.
    pub action: Action,
}

impl Request {
    /// Parses an operation and its argument.
    /// # Errors
    /// Rejects invalid arity and unsafe identifiers.
    pub fn parse(args: &[String], file: bool) -> Result<Self, Error> {
        let [first, second] = args else {
            return Err(Error::Usage);
        };
        let (slug, action) = match first.as_str() {
            "close" => (second, Action::Close),
            "hide" if !file || valid(second) => (second, Action::Hide),
            _ => (first, Action::Open(second.into())),
        };
        if !valid(slug) {
            return Err(Error::Slug(slug.clone()));
        }
        Ok(Self {
            slug: slug.clone(),
            action,
        })
    }

    /// Matches files owned by this question.
    #[must_use]
    pub fn owns(&self, name: &str) -> bool {
        let Some(suffix) = name
            .strip_prefix(&self.slug)
            .and_then(|s| s.strip_prefix('.'))
        else {
            return false;
        };
        matches!(
            suffix,
            "md" | "remind" | "asker-pane" | "answer" | "answer.seen" | "answer.processing"
        ) || suffix.ends_with(".answer.seen")
            || suffix.ends_with(".answer.processing")
    }
}

fn valid(slug: &str) -> bool {
    slug.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

struct Pane<'a> {
    id: &'a str,
    title: &'a str,
    tokens: &'a Value,
}

impl<'a> Pane<'a> {
    fn parse(row: &'a Value) -> Option<Self> {
        let id = row["pane_id"].as_str().filter(|s| !s.is_empty())?;
        let title = ["label", "terminal_title_stripped", "title"]
            .into_iter()
            .filter_map(|k| row[k].as_str())
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        Some(Self {
            id,
            title,
            tokens: &row["tokens"],
        })
    }
}

/// Ordered pane inventory.
pub struct Panes<'a>(Vec<Pane<'a>>);

impl<'a> Panes<'a> {
    /// Reads a Herdr pane list.
    #[must_use]
    pub fn parse(list: &'a Value) -> Self {
        Self(
            list["result"]["panes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Pane::parse)
                .collect(),
        )
    }
    /// Finds a live pane identifier.
    #[must_use]
    pub fn live(&self, id: &str) -> Option<&'a str> {
        self.0.iter().find(|p| p.id == id).map(|p| p.id)
    }
    /// Finds the last exact title match.
    #[must_use]
    pub fn named(&self, title: &str) -> Option<&'a str> {
        self.0.iter().rfind(|p| p.title == title).map(|p| p.id)
    }
    /// Selects a question anchor.
    /// # Errors
    /// Fails when no suitable pane exists.
    pub fn fallback(&self) -> Result<&'a str, Error> {
        self.0
            .iter()
            .rfind(|p| p.title.starts_with("Q: "))
            .map(|p| p.id)
            .or_else(|| self.named("To-do"))
            .or_else(|| {
                self.0
                    .iter()
                    .find(|p| p.tokens.get("todo").is_some())
                    .map(|p| p.id)
            })
            .or_else(|| {
                self.0
                    .iter()
                    .rfind(|p| p.tokens["role"] == "coordinator")
                    .map(|p| p.id)
            })
            .ok_or(Error::Anchor)
    }
}
