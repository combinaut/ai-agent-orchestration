use super::{Alert, Path, Paths, Result, Store, values, watch};
use crate::{
    domain::todo::{State, review::Question},
    external::todo::{Labels, live, review, state_lock},
};
use std::fmt::Write;

pub(super) fn observe(state: &mut State, labels: &Labels, dir: &Path, now: i64) -> Vec<Alert> {
    state
        .review
        .retain(|id| state.items.contains_key(id) && !state.dismissed.contains(id));
    let live = review::questions(state, labels, dir);
    state
        .review
        .observe(&live, now)
        .into_iter()
        .map(|owner| {
            let mut alert = Alert::start("TODO CHECK");
            alert.owner = Some(owner);
            alert
        })
        .collect()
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
    let path = files.state;
    let dir = files.status;
    let _guard = state_lock(&path).map_err(|e| super::super::Error::Invalid(e.to_string()))?;
    let mut state: State = serde_json::from_value(super::panel::read_state(&path)?)?;
    let herdr = crate::external::agents::herdr_binary(|| cfg.get("ORCH_HERDR_BIN").cloned());
    let labels = Labels::from_agents(live::agents(&herdr).as_deref());
    let mut batch = review::questions(&state, &labels, &dir)
        .into_iter()
        .filter(|q| q.owner == owner && state.review.due(q, now))
        .collect::<Vec<_>>();
    review::current(&dir, &mut batch);
    if batch.is_empty() {
        return Ok(());
    }
    let text = message(&batch)?;
    state.review.reserve(owner, now);
    watch::atomic(&path, &serde_json::to_vec(&state)?)?;
    if let Err(error) = watch::native::send_architect(paths, owner, &text) {
        state.review.failed(owner);
        watch::atomic(&path, &serde_json::to_vec(&state)?)?;
        return Err(error);
    }
    state.review.delivered(&batch, now);
    watch::atomic(&path, &serde_json::to_vec(&state)?)
}

fn message(batch: &[Question]) -> Result<String> {
    let mut body = String::from(
        "Still waiting on these questions? Take out what is done. Run the command beside each question that still waits.",
    );
    for q in batch {
        let text = q.id.split_once('\0').map_or("", |(_, text)| text);
        let _ = write!(body, "\n- {text}\n  orch todo keep {}", q.token());
        if body.len() > 64 * 1024 {
            return Err(super::super::Error::Invalid(
                "to-do check exceeds 64 KiB".into(),
            ));
        }
    }
    Ok(body)
}
