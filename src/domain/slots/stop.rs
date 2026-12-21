use std::time::Duration;

use super::{
    Clock, Identity, Occupant, PidField, ProcessId, Processes, Record, SavedStart, Signal,
    SlotError, SlotName, Slots,
};

/// Time for the job's take to remove the slot, on top of the kill grace.
const RELEASE_WAIT: Duration = Duration::from_secs(5);

/// Returns the live pid when slot, saved start and process agree.
fn verify(
    record: Option<&Record>,
    saved: Option<SavedStart>,
    processes: &impl Processes,
) -> Result<(ProcessId, Identity), String> {
    let text = record.map_or("", |record| record.text.as_str());
    let pid = record
        .and_then(|record| record.pid)
        .filter(|pid| processes.is_live(*pid))
        .ok_or_else(|| {
            let label = if text.is_empty() { "missing" } else { text };
            format!("pid {label} is not running")
        })?;
    let saved = saved.ok_or_else(|| format!("no start time is recorded for pid {pid}"))?;
    if saved.pid != PidField::Valid(pid) {
        return Err(format!(
            "the start time record is for pid {}, the slot holds pid {pid}",
            saved.pid
        ));
    }
    let identity = processes
        .identity(pid)
        .ok_or_else(|| format!("cannot read the start time of pid {pid}"))?;
    if identity.start == saved.start {
        Ok((pid, identity))
    } else {
        Err(format!("pid {pid} has another start time (pid reused)"))
    }
}

impl<P: Processes, C: Clock> Slots<'_, P, C> {
    /// Ends the job of a slot; the job's take then removes the slot.
    pub(crate) fn stop(
        &self,
        name: &SlotName,
        mut report: impl FnMut(String),
    ) -> Result<(), SlotError> {
        if !matches!(self.files.occupant(name), Occupant::Slot(_)) {
            return Err(SlotError::NoSuchSlot(name.clone()));
        }
        let refused = |reason| SlotError::StopRefused {
            name: name.clone(),
            reason,
        };
        let (pid, identity) = self.verify_slot(name).map_err(refused)?;
        if self.processes.signal(pid, Signal::Terminate) {
            let command = Some(identity.name)
                .filter(|command| !command.is_empty())
                .unwrap_or_else(|| "name unknown".into());
            report(format!("sent TERM to pid {pid} ({command})"));
        } else if self.processes.is_live(pid) {
            return Err(refused(format!("cannot signal pid {pid}")));
        } else {
            report(format!("pid {pid} ended before TERM"));
        }

        let grace = self.settings.kill_grace;
        if !self.wait_until(grace, || !self.processes.is_live(pid))
            && self.escalate(name, pid, &identity.start)?
        {
            report(format!("sent KILL to pid {pid} after {}s", grace.as_secs()));
        }
        let released = || self.files.occupant(name).pid() != Some(pid);
        if self.wait_until(grace + RELEASE_WAIT, released) {
            report(format!("pid {pid} stopped; slot removed"));
            Ok(())
        } else {
            let name = name.clone();
            Err(SlotError::StillHeld { name, pid })
        }
    }

    fn escalate(&self, name: &SlotName, pid: ProcessId, birth: &str) -> Result<bool, SlotError> {
        let same = matches!(self.verify_slot(name), Ok((now, current)) if now == pid && current.start == birth);
        if same {
            return Ok(self.processes.signal(pid, Signal::Kill));
        }
        if !self.processes.is_live(pid) {
            return Ok(false);
        }
        Err(SlotError::KillWithheld {
            name: name.clone(),
            pid,
        })
    }

    fn verify_slot(&self, name: &SlotName) -> Result<(ProcessId, Identity), String> {
        let occupant = self.files.occupant(name);
        verify(
            occupant.record(),
            self.files.saved_start(name),
            self.processes,
        )
    }
}

#[cfg(test)]
mod tests;
