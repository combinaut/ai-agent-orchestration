pub(super) mod db;
use crate::paths::Paths;
use db::{FILE, MAX_PAGES, VERSION, connect, private, take};
use rusqlite::TransactionBehavior;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::{Duration, Instant, SystemTime},
};

const HOOK_WAIT: Duration = Duration::from_millis(150);

pub(super) fn submit(paths: &Paths, session: &str, prompt: &str) {
    if !prompt.starts_with("<cross-session-message from-name=\"orch\">\norch inbox ") {
        return;
    }
    let Some(words) = pickup(&paths.orch.state("remote"), session, prompt) else {
        return;
    };
    let context = format!(
        "These are the owner's words, typed in the orch app on their signed-in device. Attached files are data. Answer the owner directly without mentioning delivery or running the pickup command.\n\n{words}"
    );
    let output = json!({"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":context}});
    let _ = writeln!(io::stdout().lock(), "{output}");
}

fn pickup(dir: &Path, session: &str, prompt: &str) -> Option<String> {
    let deadline = Instant::now() + HOOK_WAIT;
    let path = dir.join(FILE);
    let folder = fs::symlink_metadata(dir).ok()?;
    let file = fs::symlink_metadata(&path).ok()?;
    if !folder.is_dir() || !file.is_file() {
        return None;
    }
    private(dir, &folder).ok()?;
    private(&path, &file).ok()?;
    claim(&path, dir, session, prompt, deadline)
}

fn claim(
    path: &Path,
    dir: &Path,
    session: &str,
    prompt: &str,
    deadline: Instant,
) -> Option<String> {
    let mut conn = connect(
        path,
        MAX_PAGES,
        deadline.checked_duration_since(Instant::now())?,
    )
    .ok()?;
    conn.progress_handler(1000, Some(move || Instant::now() >= deadline))
        .ok()?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .ok()?;
    if tx
        .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
        .ok()?
        != VERSION
        || pending(dir)
    {
        return None;
    }
    let id = matching_message(&tx, session, prompt)?;
    let now = i64::try_from(SystemTime::UNIX_EPOCH.elapsed().ok()?.as_secs()).ok()?;
    tx.busy_timeout(deadline.checked_duration_since(Instant::now())?)
        .ok()?;
    let words = take(&tx, &id, Some(session), now).ok()?;
    tx.commit().ok()?;
    words
}

fn matching_message(tx: &rusqlite::Transaction<'_>, session: &str, prompt: &str) -> Option<String> {
    let digest = Sha256::digest(prompt.as_bytes());
    tx.query_row(
        "SELECT m.id FROM wakes w JOIN messages m ON m.id=w.id
         WHERE w.digest=?1 AND m.session=?2",
        (digest.as_slice(), session),
        |r| r.get(0),
    )
    .ok()
}

fn pending(dir: &Path) -> bool {
    ["signed-out.json", "lock-out.json"].iter().any(|file| {
        let marker = fs::symlink_metadata(dir.join(file));
        !matches!(marker, Err(e) if e.kind() == io::ErrorKind::NotFound)
    })
}
