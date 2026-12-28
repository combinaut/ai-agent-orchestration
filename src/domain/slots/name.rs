use std::ffi::OsStr;
use std::fmt;
use std::str::FromStr;

use super::SlotError;

/// `<architect>-<job>`, safe as a file name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotName(String);

impl FromStr for SlotName {
    type Err = SlotError;

    fn from_str(text: &str) -> Result<Self, SlotError> {
        let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte);
        let valid = text.bytes().all(allowed)
            && text.contains('-')
            && !text.starts_with(['.', '-'])
            && !text.ends_with('-');
        valid
            .then(|| Self(text.to_owned()))
            .ok_or(SlotError::InvalidName)
    }
}

impl fmt::Display for SlotName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl AsRef<OsStr> for SlotName {
    fn as_ref(&self) -> &OsStr {
        self.0.as_ref()
    }
}

/// One printable line of at most 60 characters, "-" when empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Note(String);

impl Note {
    pub(crate) fn new(text: &str) -> Self {
        let printable = |c: char| if c.is_ascii_graphic() { c } else { ' ' };
        let text: String = text.chars().map(printable).collect();
        let mut line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        line.truncate(60);
        Self(if line.is_empty() { "-".into() } else { line })
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_is_architect_and_job() {
        for name in ["a-b", "agent.x-job_2", "a-b-c", "a--b"] {
            assert_eq!(name.parse::<SlotName>().unwrap().to_string(), name);
        }
        for name in [
            "", "a", "-a-b", ".a-b", "a-", "a b-c", "a/b-c", "../a-b", "é-b",
        ] {
            assert_eq!(name.parse::<SlotName>(), Err(SlotError::InvalidName));
        }
    }

    #[test]
    fn invalid_name_lists_allowed_characters() {
        let error = "ü-1".parse::<SlotName>().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("ASCII letters, digits, _, . and -")
        );
    }

    #[test]
    fn note_is_one_short_printable_line() {
        let long = "y".repeat(100);
        for (text, note) in [
            ("unit tests", "unit tests"),
            (" a\nb\tc  é x ", "a b c x"),
            ("", "-"),
            ("\n", "-"),
            (&long, &long[..60]),
        ] {
            assert_eq!(Note::new(text).to_string(), note);
        }
    }
}
