use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{Note, ProcessId, SlotName};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    Wait { used: usize, max: usize },
    Fail { code: u8, elapsed: Duration },
    Killed { code: u8, elapsed: Duration },
    RunLong { elapsed: Duration },
}

impl Event {
    /// The line the balance watcher reads.
    pub(crate) fn line(
        self,
        now: SystemTime,
        name: &SlotName,
        pid: ProcessId,
        note: &Note,
    ) -> String {
        let (kind, detail) = match self {
            Self::Wait { used, max } => ("WAIT", format!("slots={used}/{max}")),
            Self::Fail { code, elapsed } => ("FAIL", ended(code, elapsed)),
            Self::Killed { code, elapsed } => ("KILLED", ended(code, elapsed)),
            Self::RunLong { elapsed } => ("RUNLONG", format!("elapsed={}s", elapsed.as_secs())),
        };
        let epoch = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        format!("{epoch} SLOT {kind} {name} pid={pid} {detail} note={note}\n")
    }
}

fn ended(code: u8, elapsed: Duration) -> String {
    format!("code={code} elapsed={}s", elapsed.as_secs())
}
