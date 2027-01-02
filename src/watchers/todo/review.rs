use super::{Alert, Paths, Result, Store, values, watch};
use crate::{
    domain::todo::{State, review::Question},
    external::todo::{Labels, live, review, state_lock},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fmt::Write, path::Path};

pub(super) fn observe(state: &mut State, labels: &Labels, base: &Path, now: i64) -> Vec<Alert> {
    state
        .review
        .retain(|id| state.items.contains_key(id) && !state.dismissed.contains(id));
    let live = review::questions(state, labels);
    let mut turns = std::collections::BTreeMap::new();
    for q in &live {
        let turn = turns
            .entry(&q.owner)
            .or_insert_with(|| crate::external::todo::turn::latest(base, &q.owner));
        if let Some((at, ended)) = *turn {
            state.review.prompt(q, at, ended);
        }
    }
    state
        .review
        .observe(&live, now, |owner| {
            watch::native::architect_binding(base, owner)
                .ok()
                .map(|binding| receiver(&binding))
        })
        .into_iter()
        .filter(|owner| bound(state, base, owner, now).is_some())
        .map(|owner| {
            let mut alert = Alert::start("TODO CHECK");
            alert.owner = Some(owner);
            alert
        })
        .collect()
}

fn receiver(binding: &Value) -> String {
    let identity = (&binding["session_id"], &binding["proc_start"]);
    hex::encode(Sha256::digest(serde_json::json!(identity).to_string()))
}

fn bound(state: &mut State, base: &Path, owner: &str, now: i64) -> Option<Value> {
    if let Ok(binding) = watch::native::architect_binding(base, owner) {
        if state.review.rebound(owner) {
            eprintln!("todo check for {owner}: binding restored");
        }
        return Some(binding);
    }
    if state.review.unbound(owner, now) {
        eprintln!("todo check for {owner}: missing binding");
    }
    None
}

pub(in crate::watchers) fn deliver(
    db: &Store,
    paths: &Paths,
    item: &watch::Pending,
    now: i64,
) -> Result<()> {
    if !db.retry(item.id, now)? {
        return Ok(());
    }
    if let Some(owner) = item.alert.owner.as_deref()
        && let Err(e) = send(paths, owner, now)
    {
        eprintln!("todo check for {owner}: {e}");
    }
    db.sent(item.id)
}

fn send(paths: &Paths, owner: &str, now: i64) -> Result<()> {
    let cfg = values()?;
    let base = paths.claude.root().join("coordinator");
    let files = super::panel::Files::resolve(paths, &base, &cfg);
    let herdr = crate::external::agents::herdr_binary(|| cfg.get("ORCH_HERDR_BIN").cloned());
    let labels = Labels::from_agents(live::agents(&herdr).as_deref());
    let Some((batch, text, binding)) = reserve(&files, &labels, owner, now)? else {
        return Ok(());
    };
    let result = watch::native::send_bound(paths, &binding, &text);
    let _guard = lock(&files.state)?;
    let mut state = load(&files.state)?;
    state.review.finish(&batch, now, result.is_ok());
    watch::atomic(&files.state, &serde_json::to_vec(&state)?)?;
    result
}

fn lock(path: &Path) -> Result<std::fs::File> {
    state_lock(path).map_err(|e| super::super::Error::Invalid(e.to_string()))
}

fn load(path: &Path) -> Result<State> {
    Ok(serde_json::from_value(super::panel::read_state(path)?)?)
}

fn reserve(
    files: &super::panel::Files,
    labels: &Labels,
    owner: &str,
    now: i64,
) -> Result<Option<(Vec<Question>, String, Value)>> {
    let _guard = lock(&files.state)?;
    let mut state = load(&files.state)?;
    let Some(binding) = bound(&mut state, &files.base, owner, now) else {
        watch::atomic(&files.state, &serde_json::to_vec(&state)?)?;
        return Ok(None);
    };
    let mut batch = review::questions(&state, labels)
        .into_iter()
        .filter(|q| q.owner == owner && state.review.due(q, now))
        .collect::<Vec<_>>();
    review::current(&files.status, &mut batch);
    if batch.is_empty() {
        return Ok(None);
    }
    let text = message(&mut batch)?;
    state.review.reserve(&batch, &receiver(&binding), now);
    watch::atomic(&files.state, &serde_json::to_vec(&state)?)?;
    Ok(Some((batch, text, binding)))
}

fn message(batch: &mut Vec<Question>) -> Result<String> {
    let mut body = String::from(
        "Still waiting on these questions? Take out what is done. Run the command beside each question that still waits.",
    );
    batch.retain(|q| {
        let text = q.id.split_once('\0').map_or("", |(_, text)| text);
        let start = body.len();
        let _ = write!(body, "\n- {text}\n  orch todo keep {}", q.token());
        if body.len() > 64 * 1024 {
            body.truncate(start);
            return false;
        }
        true
    });
    if batch.is_empty() {
        return Err(super::super::Error::Invalid(
            "to-do check exceeds 64 KiB".into(),
        ));
    }
    Ok(body)
}

#[test]
fn oversized_question_leaves_room_for_short_questions() {
    let oversized = || Question {
        id: format!("workspace-w1.md\0{}", "x".repeat(64 * 1024)),
        owner: "w1".into(),
        generation: 1,
    };
    let mut batch = vec![oversized()];
    assert!(message(&mut batch).is_err());
    batch.push(oversized());
    batch.push(Question {
        id: "workspace-w1.md\0Ship?".into(),
        owner: "w1".into(),
        generation: 1,
    });
    assert!(message(&mut batch).unwrap().contains("Ship?"));
    assert_eq!(batch.len(), 1);
}

#[test]
fn restarting_the_same_session_changes_the_receiver() {
    let mut binding = serde_json::json!({"session_id": "same", "proc_start": 1});
    let first = receiver(&binding);
    binding["proc_start"] = 2.into();
    assert_ne!(receiver(&binding), first);
}
