use super::{
    Alert, Path, PathBuf, Paths, Result, Submission, live, records, routing, values, watch,
};
use crate::external::agents::herdr_binary;

pub(crate) fn deliver(paths: &Paths, a: &Alert, message: &str, now: i64) -> Result<bool> {
    let root = paths.claude.root().join("coordinator");
    let cfg = values()?;
    let files = super::super::panel::Files::resolve(paths, &root, &cfg);
    let names = routing::owners(&cfg);
    let herdr = herdr_binary(|| cfg.get("ORCH_HERDR_BIN").cloned());
    let agents = live::agents(&herdr);
    let guard = watch::lock(&files.questions, ".answers")?;
    let Some((path, mut row)) = find(&root, &files.state, a)? else {
        return Ok(true);
    };
    let Some(owner) = resolve(&mut row, &path, names)? else {
        return Ok(false);
    };
    if row.event(&owner) != *a {
        return Ok(true);
    }
    if row.waiting(&path, paths.claude.root(), &cfg, &owner, agents.as_deref())? {
        return Ok(false);
    }
    row.other.insert("sending".into(), now.into());
    watch::atomic(&path, &serde_json::to_vec(&row)?)?;
    drop(guard);
    let result = watch::send(paths, a, message);
    finish(&files.questions, &path, row, now, result)
}

fn resolve(
    row: &mut Submission,
    path: &Path,
    names: Result<super::BTreeMap<String, String>>,
) -> Result<Option<String>> {
    let owner = row.resolve(path, &names)?.map(str::to_owned);
    names?;
    Ok(owner)
}

fn find(root: &Path, state: &Path, alert: &Alert) -> Result<Option<(PathBuf, Submission)>> {
    let data = super::super::panel::read_state(state)?;
    for path in records(root)? {
        let row = Submission::read(&path)?;
        if row.delivered_at.is_none()
            && !row.other.contains_key("sending")
            && row.current(&data["first_seen"][&row.item_id])
            && alert.text.contains(&format!(" id={} ", row.id))
        {
            return Ok(Some((path, row)));
        }
    }
    Ok(None)
}

fn finish(
    questions: &Path,
    path: &Path,
    mut row: Submission,
    now: i64,
    result: Result<()>,
) -> Result<bool> {
    let _guard = watch::lock(questions, ".answers")?;
    if !path.try_exists()? {
        return Ok(true);
    }
    let data: serde_json::Value = serde_json::from_str(&watch::read(path, 65536)?)?;
    if data["id"] != row.id
        || data["sending"] != now
        || data["generation"] != row.generation
        || data["item_id"] != row.item_id
        || data["answer"] != row.answer
        || data["discarded"] == true
    {
        return Ok(true);
    }
    row.other.remove("sending");
    match result {
        Ok(()) => {
            row.other.remove("failure");
            row.delivered_at = Some(now.into());
        }
        Err(error) => {
            row.other
                .insert("failure".into(), format!("delivery failed: {error}").into());
            watch::atomic(path, &serde_json::to_vec(&row)?)?;
            return Err(error);
        }
    }
    watch::atomic(path, &serde_json::to_vec(&row)?)?;
    Ok(true)
}
