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

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let digits = text.bytes().all(|byte| byte.is_ascii_digit());
        (digits && !text.starts_with('0'))
            .then(|| text.parse().ok())
            .flatten()
            .and_then(Self::new)
    }

    pub(crate) fn get(self) -> i32 {
        self.0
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

impl Record {
    /// Returns `None` for content with a NUL byte.
    pub(crate) fn parse(content: &[u8]) -> Option<Self> {
        if content.contains(&0) {
            return None;
        }
        let content = String::from_utf8_lossy(content);
        let mut words = content.split_ascii_whitespace();
        let text = words.next().unwrap_or_default();
        let group = words.next().unwrap_or(text);
        Some(Self {
            text: text.to_owned(),
            pid: ProcessId::parse(text),
            group: ProcessId::parse(group).filter(|_| words.next().is_none()),
        })
    }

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

/// A readable file in the slot folder.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) name: OsString,
    pub(crate) record: Record,
    pub(crate) is_link: bool,
    pub(crate) modified: SystemTime,
    pub(crate) note: Option<String>,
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
            let record = Record::parse(content.as_bytes()).unwrap();
            assert_eq!((record.pid, record.group), (pid, group), "{content:?}");
        }
        assert_eq!(Record::parse(b"12\0"), None);
    }
}
