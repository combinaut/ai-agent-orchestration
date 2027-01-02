use super::{
    agents::{
        AgentsSnapshot, AiFamily, MAX_AGENTS, MAX_FAMILY, MAX_MODEL, MAX_NAME, Role, clean_task,
        clean_text,
    },
    machine::MachineSnapshot,
    prs::{MAX_PRS, PrsSnapshot},
    todo::{MAX_TODO_ITEMS, TodoSnapshot},
};
use serde::{Serialize, Serializer, ser::Error};

trait Rows: Clone {
    fn redact(&mut self) {}
    fn count(&self) -> usize;
    fn truncate_rows(&mut self, keep: usize);
}

fn bounded<T: Rows>(
    mut view: T,
    bytes: usize,
    max_rows: usize,
    encode: impl Fn(&T, &mut [u8]) -> serde_json::Result<()>,
) -> Result<T, &'static str> {
    view.redact();
    let mut buffer = vec![0; bytes];
    let mut high = view.count().min(max_rows);
    view.truncate_rows(high);
    if encode(&view, &mut buffer).is_ok() {
        return Ok(view);
    }
    let mut low = 0;
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        let mut candidate = view.clone();
        candidate.truncate_rows(mid);
        if encode(&candidate, &mut buffer).is_ok() {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    view.truncate_rows(low);
    encode(&view, &mut buffer).map_err(|_| "snapshot metadata exceeds JSON limit")?;
    Ok(view)
}

// The remote derive writes the same fields for the size check and the response.
macro_rules! snapshot {
    ($ty:ty, $kib:literal, $rows:expr) => {
        impl Serialize for $ty {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let view = bounded(self.clone(), $kib * 1024, $rows, |value, out| {
                    Self::serialize(value, &mut serde_json::Serializer::new(out))
                })
                .map_err(S::Error::custom)?;
                Self::serialize(&view, serializer)
            }
        }
    };
}

snapshot!(PrsSnapshot, 192, MAX_PRS);
// Estimate: 64 to-dos x 4,624 bytes + 64,000 bytes of texts = 359,936 bytes.
snapshot!(TodoSnapshot, 360, MAX_TODO_ITEMS);
snapshot!(AgentsSnapshot, 64, MAX_AGENTS);
snapshot!(MachineSnapshot, 8, usize::MAX);

fn take<T>(rows: &mut Vec<T>, left: &mut usize) {
    rows.truncate(*left);
    *left -= rows.len();
}

impl Rows for PrsSnapshot {
    fn count(&self) -> usize {
        self.items.len()
    }

    fn truncate_rows(&mut self, keep: usize) {
        self.omitted += self.count() - keep;
        self.items.truncate(keep);
    }
}

impl Rows for TodoSnapshot {
    fn count(&self) -> usize {
        self.shown_count()
    }

    fn truncate_rows(&mut self, mut keep: usize) {
        self.omitted += self.count() - keep;
        take(&mut self.merges, &mut keep);
        take(&mut self.questions, &mut keep);
        take(&mut self.stuck, &mut keep);
        if let Some(later) = &mut self.later {
            take(later, &mut keep);
        }
    }
}

impl Rows for MachineSnapshot {
    fn count(&self) -> usize {
        self.usage.len() + self.host.len() + self.active_slots.len()
    }

    fn truncate_rows(&mut self, mut keep: usize) {
        let slots = self.active_slots.len();
        let dropped = self.count() - keep;
        take(&mut self.usage, &mut keep);
        take(&mut self.host, &mut keep);
        take(&mut self.active_slots, &mut keep);
        let removed_slots = slots - self.active_slots.len();
        self.slots_omitted += removed_slots;
        self.omitted += dropped - removed_slots;
    }
}

impl Rows for AgentsSnapshot {
    fn redact(&mut self) {
        let grouped = self
            .groups
            .iter_mut()
            .flat_map(|g| g.architect.iter_mut().chain(&mut g.workers));
        for row in self
            .coordinator
            .iter_mut()
            .chain(grouped)
            .chain(&mut self.others)
        {
            row.name = clean_text(&row.name, MAX_NAME);
            row.task = row.task.as_deref().and_then(|t| clean_task(t, &row.name));
            row.owner_name = row
                .owner_name
                .as_ref()
                .filter(|_| row.role == Role::Worker)
                .map(|name| clean_text(name, MAX_NAME));
            row.model = row.model.as_ref().map(|m| clean_text(m, MAX_MODEL));
            if let AiFamily::Other(name) = &mut row.family {
                *name = clean_text(name, MAX_FAMILY);
            }
        }
    }

    fn count(&self) -> usize {
        self.total_shown()
    }

    fn truncate_rows(&mut self, mut keep: usize) {
        self.omitted += self.count() - keep;
        take_agent(&mut self.coordinator, &mut keep);
        for group in &mut self.groups {
            take_agent(&mut group.architect, &mut keep);
            take(&mut group.workers, &mut keep);
        }
        self.groups
            .retain(|g| g.architect.is_some() || !g.workers.is_empty());
        take(&mut self.others, &mut keep);
    }
}

fn take_agent<T>(row: &mut Option<T>, left: &mut usize) {
    if *left == 0 {
        *row = None;
    } else {
        *left -= usize::from(row.is_some());
    }
}

#[cfg(test)]
mod tests;
