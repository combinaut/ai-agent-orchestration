use std::ffi::OsString;
use std::fmt;
use std::time::SystemTime;

use super::Processes;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ProcessId(i32);

impl ProcessId {
    pub(crate) fn new(id: u32) -> Option<Self> {
        i32::try_from(id).ok().filter(|id| *id > 0).map(Self)
    }

    /// Ids are positive, so this is always the real one.
    pub(crate) fn own() -> Self {
        Self(i32::try_from(std::process::id()).unwrap_or(i32::MAX))
    }

    pub(crate) fn get(self) -> i32 {
        self.0
    }
}

impl std::str::FromStr for ProcessId {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.starts_with('0') || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(());
        }
        text.parse().ok().and_then(Self::new).ok_or(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PidField {
    Missing,
    Invalid(String),
    Valid(ProcessId),
}

impl From<&str> for PidField {
    fn from(text: &str) -> Self {
        match text.parse() {
            Ok(pid) => Self::Valid(pid),
            Err(()) if text.is_empty() => Self::Missing,
            Err(()) => Self::Invalid(text.to_owned()),
        }
    }
}

impl fmt::Display for PidField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => Ok(()),
            Self::Invalid(text) => f.write_str(text),
            Self::Valid(pid) => pid.fmt(f),
        }
    }
}

impl fmt::Display for ProcessId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What a slot file says: a process and its group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Record {
    /// The first word of the file.
    pub(crate) text: String,
    pub(crate) pid: Option<ProcessId>,
    pub(crate) group: Option<ProcessId>,
}

impl TryFrom<&[u8]> for Record {
    type Error = ();
    fn try_from(content: &[u8]) -> Result<Self, Self::Error> {
        if content.contains(&0) {
            return Err(());
        }
        let content = String::from_utf8_lossy(content);
        let mut words = content.split_ascii_whitespace();
        let text = words.next().unwrap_or_default();
        let group = words.next().unwrap_or(text);
        Ok(Self {
            text: text.to_owned(),
            pid: text.parse().ok(),
            group: group.parse().ok().filter(|_| words.next().is_none()),
        })
    }
}

impl Record {
    pub(crate) fn has_valid_ids(&self) -> bool {
        self.pid.is_some() && self.group.is_some()
    }

    pub(crate) fn is_live(&self, processes: &impl Processes) -> bool {
        self.pid.is_some_and(|pid| processes.is_live(pid))
            || self
                .group
                .is_some_and(|group| processes.is_group_live(group))
    }
}

/// A visible slot, including an unreadable reservation.
#[derive(Clone, Debug)]
pub(crate) struct SlotFile {
    pub(crate) name: OsString,
    pub(crate) entry: Entry,
    pub(crate) modified: SystemTime,
}

#[derive(Clone, Debug)]
pub(crate) enum Entry {
    Readable { record: Record, is_link: bool },
    Unreadable,
}

impl Entry {
    pub(crate) fn is_live(&self, processes: &impl Processes) -> bool {
        match self {
            Self::Readable { record, .. } => record.is_live(processes),
            Self::Unreadable => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_reads_pid_and_group() {
        let id = ProcessId::new;
        for (content, pid, group) in [
            ("12\n", id(12), id(12)),
            ("12", id(12), id(12)),
            ("12 34\n", id(12), id(34)),
            ("12\n34\n", id(12), id(34)),
            ("12 group", id(12), None),
            ("12 34 56", id(12), None),
            ("012", None, None),
            ("0", None, None),
            ("-5", None, None),
            ("2147483648", None, None),
            ("", None, None),
        ] {
            let record = Record::try_from(content.as_bytes()).unwrap();
            assert_eq!((record.pid, record.group), (pid, group), "{content:?}");
        }
        assert!(Record::try_from(&b"12\0"[..]).is_err());
    }
}
