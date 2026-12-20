mod error;
mod record;
mod settings;

pub(crate) use error::SlotError;
pub(crate) use record::{Entry, ProcessId, Processes, Record};
pub(crate) use settings::{Settings, Values};

use std::time::SystemTime;

/// One line per slot: name, pid, age, note and state.
pub(crate) fn list(
    entries: &[Entry],
    processes: &impl Processes,
    now: SystemTime,
) -> impl Iterator<Item = String> {
    entries.iter().map(move |entry| {
        let Entry { record, note, .. } = entry;
        let pid = Some(record.text.as_str()).filter(|text| !text.is_empty());
        let age = now.duration_since(entry.modified).unwrap_or_default();
        format!(
            "{} pid={} age={}s note={} {}",
            entry.name.display(),
            pid.unwrap_or("invalid"),
            age.as_secs(),
            note.as_deref()
                .filter(|note| !note.is_empty())
                .unwrap_or("-"),
            if record.is_live(processes) {
                "live"
            } else {
                "stale"
            }
        )
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    struct Live(&'static [u32]);

    impl Processes for Live {
        fn is_live(&self, pid: ProcessId) -> bool {
            self.0.iter().any(|id| ProcessId::new(*id) == Some(pid))
        }

        fn is_group_live(&self, _: ProcessId) -> bool {
            false
        }
    }

    #[test]
    fn list_shows_note_age_and_state() {
        let entry = |name: &str, content: &str, note: Option<&str>| Entry {
            name: name.into(),
            record: Record::parse(content.as_bytes()).unwrap(),
            modified: SystemTime::UNIX_EPOCH,
            note: note.map(Into::into),
        };
        let entries = [
            entry("a-live", "12", Some("unit tests")),
            entry("a-stale", "13", None),
            entry("a-empty", "", None),
        ];
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(7);
        assert_eq!(
            list(&entries, &Live(&[12]), now).collect::<Vec<_>>(),
            [
                "a-live pid=12 age=7s note=unit tests live",
                "a-stale pid=13 age=7s note=- stale",
                "a-empty pid=invalid age=7s note=- stale",
            ]
        );
    }
}
