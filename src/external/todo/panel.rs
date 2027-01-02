mod actions;
use super::{Config, Files, jump, load, publish};
use crate::{
    external::popup::{lock, now},
    todo::{Error, Hidden, Visibility, follow::Row, truthy},
};
use serde_json::Value;
use std::{collections::HashSet, fs, io, path::PathBuf};

pub(crate) struct Store {
    files: Files,
    hidden: PathBuf,
    feed: PathBuf,
    herdr: String,
    pane: Option<String>,
    reported: Option<usize>,
    pub flagged: HashSet<String>,
    demo: Option<tempfile::TempDir>,
}

impl Store {
    pub(crate) fn new(
        files: Files,
        config: &Config,
        pane: Option<String>,
        demo: bool,
    ) -> io::Result<Self> {
        let scratch = demo.then(tempfile::tempdir).transpose()?;
        let files = if let Some(root) = &scratch {
            sample(root.path())?
        } else {
            files
        };
        Ok(Self {
            hidden: files.output.with_file_name("user-todo-state.json"),
            feed: config
                .coordinator
                .join("watchers/prod-context/coordinator-feed.log"),
            files,
            herdr: config.herdr(),
            pane: pane.or_else(|| std::env::var("HERDR_PANE_ID").ok()),
            reported: None,
            flagged: HashSet::new(),
            demo: scratch,
        })
    }
    pub(crate) fn is_demo(&self) -> bool {
        self.demo.is_some()
    }

    pub(crate) fn report(&mut self, count: usize) {
        if let Some(pane) = &self.pane
            && self.reported != Some(count)
            && self.demo.is_none()
        {
            jump::report(&self.herdr, pane, count);
            self.reported = Some(count);
        }
    }

    fn hidden(&self) -> Result<Hidden, Error> {
        match fs::read(&self.hidden) {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Hidden::default()),
            Err(e) => Err(e.into()),
        }
    }
    fn change(&self, edit: impl FnOnce(&mut Hidden)) -> Result<(), Error> {
        let _guard = lock(&self.hidden.with_extension("lock"))?;
        let mut saved = self.hidden()?;
        edit(&mut saved);
        publish(&self.hidden, &serde_json::to_vec(&saved)?)
    }

    pub(crate) fn rows(&mut self) -> Result<Vec<(Row, Option<f64>)>, Error> {
        let markdown = fs::read_to_string(&self.files.output).unwrap_or_default();
        let state = load(&self.files.state)?;
        let rows = state.rows(&markdown);
        let hidden = self.hidden()?;
        let mut result = vec![];
        let mut seen = HashSet::new();
        let time = now();
        for row in rows {
            if !seen.insert(row.id.clone()) {
                continue;
            }
            let later = match hidden.visibility(row.wait(), time) {
                Visibility::Dismissed => continue,
                Visibility::Open => None,
                Visibility::Later(t) => Some(t),
                Visibility::Due => {
                    self.expire(&row, time)?;
                    None
                }
            };
            let later = if state.review.held(&row.id) {
                Some(f64::MAX)
            } else {
                later
            };
            result.push((row, later));
        }
        Ok(result)
    }

    fn expire(&mut self, row: &Row, time: f64) -> Result<(), Error> {
        let mut expired = false;
        self.change(|saved| {
            expired = saved.expire(row.wait(), time);
        })?;
        if expired {
            self.flagged.insert(row.id.clone());
        }
        Ok(())
    }

    pub(crate) fn queued(&self) -> io::Result<Vec<Value>> {
        let mut rows = self.files.records()?;
        rows.retain(|r| !truthy(&r["discarded"]) && !truthy(&r["delivered_at"]));
        rows.sort_by(|a, b| {
            a["at"]
                .as_f64()
                .unwrap_or_default()
                .total_cmp(&b["at"].as_f64().unwrap_or_default())
        });
        Ok(rows)
    }
}

fn sample(root: &std::path::Path) -> io::Result<Files> {
    let output = root.join("demo.md");
    fs::write(
        &output,
        "## Architect::Billing.md\n- [1h] Merge approved for 128 after reviews -> https://github.com/example/shop/pull/128\n## Architect::Tooling.md\n- [3h] Which PR to open first (131 or 120) -> Architect::Frontend\n## Architect::Setup.md\n- [now] Audit done: 12 fixes ranked; say which to start",
    )?;
    let queue = root.join("queue");
    fs::create_dir(&queue)?;
    let record = serde_json::json!({"id":"todo-demo","key":"demo","architect":"Architect::Billing","text":"Ship the invoice fix now or after the audit?","answer":"after the audit","failure":"cannot reach Herdr","at":now()-300.});
    fs::write(queue.join("demo.json"), record.to_string())?;
    Ok(Files {
        output,
        queue,
        state: root.join("state"),
        status: root.join("status"),
        questions: root.join("questions"),
    })
}
