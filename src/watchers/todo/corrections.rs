use super::{Alert, State, Status, watch};
use crate::external::todo::Labels;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

#[derive(Default)]
pub(super) struct Corrections(BTreeMap<String, Vec<String>>);

impl Corrections {
    pub(super) fn parse(&mut self, source: &str, text: &str) -> Status {
        crate::domain::todo::Source::inspect(text, |note| {
            let notes = self.0.entry(source.into()).or_default();
            if notes.len() < 512 {
                notes.push(hex::encode(Sha256::digest(note)));
            }
        })
        .map_or(Status::Parked, Status::Active)
    }

    pub(super) fn alerts(
        &self,
        base: &Path,
        labels: &Labels,
        old: &State,
        next: &mut State,
    ) -> Vec<Alert> {
        let mut alerts = Vec::new();
        let mut left = 512;
        for (source, notes) in &self.0 {
            let owner = labels
                .0
                .as_ref()
                .and_then(|r| r.owner(source))
                .filter(|owner| watch::native::architect_binding(base, owner).is_ok());
            let batch = &notes[..notes.len().min(left)];
            left -= batch.len();
            let changed = record(batch, source, old, next, owner.is_some());
            if let Some(owner) = owner.filter(|_| changed) {
                alerts.push(correction(owner));
            }
        }
        alerts
    }
}

fn record(notes: &[String], source: &str, old: &State, next: &mut State, bound: bool) -> bool {
    let mut changed = false;
    for digest in notes {
        let key = format!("correction:{source}\0{digest}");
        changed |= remember(old, next, key, bound);
    }
    changed
}

fn remember(old: &State, next: &mut State, key: String, bound: bool) -> bool {
    let known = old.since.contains_key(&key);
    if known || bound {
        next.since.insert(key, 1);
    }
    bound && !known
}

fn correction(owner: &str) -> Alert {
    let mut alert = Alert::start(
        "TODO FORMAT Check your Waits on the user section. Move notes and answered items elsewhere. Use one question per line, for example\n- Ask: Which day? | Why: Most trips start later. [1: Today] [2: Tomorrow] [pick: 2]",
    );
    alert.owner = Some(owner.to_owned());
    alert
}

#[test]
fn correction_waits_for_binding_and_survives_repeat_scans() {
    let old = State::default();
    let mut first = State::default();
    assert!(!remember(&old, &mut first, "n".into(), false));
    assert!(remember(&old, &mut first, "n".into(), true));
    let mut second = State::default();
    assert!(!remember(&first, &mut second, "n".into(), true));
    assert!(remember(&first, &mut second, "changed".into(), true));
}
