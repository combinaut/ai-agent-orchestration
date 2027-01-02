use super::{Config, Files, publish, read};
use crate::domain::{
    remote::todo::{answer, stable_id, wait_key},
    todo::{Hidden, Source, Visibility, follow::Row},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Submission {
    pub id: String,
    pub version: String,
    request_id: Option<String>,
    choice: Option<usize>,
    text: Option<String>,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Failure {
    Changed,
    Answered,
    Reused,
    Invalid,
    Busy,
    Denied,
}
use Failure::{Answered, Busy, Changed, Denied, Invalid, Reused};

impl Submission {
    pub(crate) fn validate(&self, wake: bool) -> Result<(), Failure> {
        let valid = match (&self.request_id, self.choice, &self.text) {
            (None, None, None) => wake,
            (Some(id), choice, text)
                if !wake
                    && id.len() == 32
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) =>
            {
                match (choice, text) {
                    (Some(1..=9), None) => true,
                    (None, Some(t)) => {
                        !t.trim().is_empty() && t.chars().count() <= 512 && !t.contains('\0')
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        valid.then_some(()).ok_or(Invalid)
    }

    fn origin(&self, device: &str) -> Value {
        let body = json!([self.id, self.version, self.choice, self.text]);
        let digest = hex::encode(Sha256::digest(body.to_string()));
        json!({"device":device,"request_id":self.request_id,"digest":digest,"version":self.version})
    }
}

pub(crate) fn submit(
    request: &Submission,
    device: &str,
    live: bool,
    allowed: impl FnOnce() -> bool,
) -> Result<(), Failure> {
    let config = Config::load().map_err(|_| Busy)?;
    let runtime = |key, name| config.paths.claude.runtime_file(config.path(key, name));
    let files = Files {
        status: config.status_dir(),
        state: runtime("ORCH_USER_TODO_STATE", "user-todo.state.json"),
        output: runtime("ORCH_USER_TODO_OUTPUT", "user-todo.md"),
        queue: config.coordinator.join("todo-answers"),
        questions: config.path("ORCH_USER_QUESTIONS_DIR", "questions"),
    };
    files.submit(request, device, live, allowed)
}

impl Files {
    fn submit(
        &self,
        request: &Submission,
        device: &str,
        live: bool,
        allowed: impl FnOnce() -> bool,
    ) -> Result<(), Failure> {
        let _queue = self.queue_lock().map_err(|_| Busy)?;
        let mut lock = self.state.as_os_str().to_owned();
        lock.push(".lock");
        let _state =
            crate::external::popup::try_lock(std::path::Path::new(&lock)).map_err(|_| Busy)?;
        if !allowed() {
            return Err(Denied);
        }
        let origin = request.origin(device);
        if self.replay(&origin)? {
            return Ok(());
        }
        if !live {
            return Err(Changed);
        }
        let row = self.current(request)?;
        self.apply(request, &row, &origin)
    }

    fn apply(&self, request: &Submission, row: &Row, origin: &Value) -> Result<(), Failure> {
        let fields = answer::fields(row).ok_or(Changed)?;
        let path = self.output.with_file_name("user-todo-state.json");
        let _hidden =
            crate::external::popup::try_lock(&path.with_extension("lock")).map_err(|_| Busy)?;
        let mut view: Hidden = read::read_bounded(&path, 8 * 1024 * 1024)
            .map_err(|_| Busy)?
            .map(|b| serde_json::from_slice(&b))
            .transpose()
            .map_err(|_| Busy)?
            .unwrap_or_default();
        let visible = view.visibility(row.wait(), crate::external::popup::now());
        if request.request_id.is_none() {
            if !matches!(visible, Visibility::Later(_)) {
                return Err(Changed);
            }
            view.remind(row.wait(), None);
            return publish(&path, &serde_json::to_vec(&view).map_err(|_| Busy)?).map_err(|_| Busy);
        }
        if !matches!(visible, Visibility::Open | Visibility::Due) {
            return Err(Changed);
        }
        let text = match request.choice {
            Some(n) => fields
                .choices
                .get(n.checked_sub(1).ok_or(Invalid)?)
                .ok_or(Invalid)?,
            None => request.text.as_ref().ok_or(Invalid)?,
        };
        self.commit(row, Some(text), origin).map_err(|_| Busy)
    }

    fn current(&self, request: &Submission) -> Result<Row, Failure> {
        let bytes = read::read_bounded(&self.state, 8 * 1024 * 1024)
            .map_err(|_| Busy)?
            .ok_or(Changed)?;
        let saved: crate::domain::todo::State = serde_json::from_slice(&bytes).map_err(|_| Busy)?;
        let raw = crate::external::watch::read(&self.output, 8 * 1024 * 1024).map_err(|_| Busy)?;
        let mut rows = saved.rows(&raw).into_iter().filter(|r| {
            stable_id("w", &wait_key(r)) == request.id && answer::version(r) == request.version
        });
        let row = rows.next().ok_or(Changed)?;
        if rows.next().is_some()
            || row.source.contains('/')
            || std::path::Path::new(&row.source)
                .extension()
                .is_none_or(|e| e != "md")
        {
            return Err(Changed);
        }
        let raw = crate::external::watch::read(&self.status.join(&row.source), 256 * 1024)
            .map_err(|_| Changed)?;
        if !Source::waits(&raw).is_some_and(|items| items.contains(&row.text)) {
            return Err(Changed);
        }
        Ok(row)
    }

    fn replay(&self, origin: &Value) -> Result<bool, Failure> {
        for record in self.records().map_err(|_| Busy)? {
            let saved = &record["origin"];
            if !origin["request_id"].is_null()
                && saved["device"] == origin["device"]
                && saved["request_id"] == origin["request_id"]
            {
                return (saved == origin).then_some(true).ok_or(Reused);
            }
            if saved["version"] == origin["version"] {
                return Err(Answered);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod remote;
