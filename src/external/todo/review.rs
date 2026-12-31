use super::{Files, Labels, live, load, publish, state_lock};
use crate::{
    domain::{
        agents::architect::live_architect,
        todo::{Error, Source, State, follow::PANE, review::Question},
    },
    external::agents::{Client, identity},
};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

pub(crate) fn questions(state: &State, labels: &Labels, dir: &Path) -> Vec<Question> {
    let Some(roster) = &labels.0 else {
        return Vec::new();
    };
    let mut revisions = BTreeMap::new();
    state
        .items
        .values()
        .filter_map(|item| {
            let source = &item.source;
            if source.contains('/')
                || item.text.starts_with(PANE)
                || state.dismissed.contains(&item.id)
                || state.parked_sources.contains(source)
                || !state.presence.visible(source)
            {
                return None;
            }
            let owner = roster.owner(source)?;
            let generation =
                Duration::try_from_secs_f64(state.first_seen.get(&item.id)?.as_f64()?).ok()?;
            let revision = *revisions
                .entry(source)
                .or_insert_with(|| revision(&dir.join(source)));
            Some(Question {
                id: item.id.clone(),
                owner: owner.into(),
                generation: i64::try_from(generation.as_secs()).ok()?,
                revision: revision?,
            })
        })
        .collect()
}

fn revision(path: &Path) -> Option<u64> {
    let modified = path.metadata().ok()?.modified().ok()?;
    u64::try_from(
        modified
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?
            .as_nanos(),
    )
    .ok()
}

pub(crate) fn current(dir: &Path, questions: &mut Vec<Question>) {
    let mut files = BTreeMap::new();
    questions.retain(|q| {
        let Some((source, text)) = q.id.split_once('\0') else {
            return false;
        };
        let items = files.entry(source.to_owned()).or_insert_with(|| {
            let path = dir.join(source);
            let raw = crate::external::watch::read(&path, 256 * 1024).ok()?;
            let waits = Source::waits(&raw)?
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>();
            Some((revision(&path)?, waits))
        });
        items
            .as_ref()
            .is_some_and(|(stamp, waits)| *stamp == q.revision && waits.contains(text))
    });
}

pub(crate) fn keep(files: &Files, herdr: &str, token: &str) -> Result<(), Error> {
    let client = Client::with_bin(herdr.into(), Some(Instant::now() + Duration::from_secs(5)));
    let caller = identity(&client).map_err(|e| Error::Config(e.to_string()))?;
    let agents = live::agents(herdr).ok_or_else(|| Error::Config("cannot reach Herdr".into()))?;
    let owner = agents
        .iter()
        .find(|a| {
            live_architect(a)
                && a["pane_id"] == caller["pane"]
                && a["workspace_id"] == caller["workspace"]
        })
        .and_then(|a| a["workspace_id"].as_str())
        .ok_or_else(|| Error::Config("run keep from the owning architect pane".into()))?;
    let labels = Labels::from_agents(Some(&agents));
    let _guard = state_lock(&files.state)?;
    let mut state = load(&files.state)?;
    let mut matches = questions(&state, &labels, &files.status)
        .into_iter()
        .filter(|q| q.owner == owner && q.token() == token)
        .collect::<Vec<_>>();
    current(&files.status, &mut matches);
    let [q] = matches.as_slice() else {
        return Err(Error::Config(
            "no matching question in this workspace".into(),
        ));
    };
    if !state.review.keep(q, jiff::Timestamp::now().as_second()) {
        return Err(Error::Config("question changed or was answered".into()));
    }
    publish(&files.state, &serde_json::to_vec(&state)?)
}
