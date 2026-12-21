use super::{Error, Path, Result, Store, Value, fs, io, json, now, signals, writing};
use rustix::process::{Pid, test_kill_process};

pub(super) fn alive(v: &Value) -> bool {
    let Some(raw) = v.get("asker_pid") else {
        return true;
    };
    raw.as_u64()
        .and_then(|n| i32::try_from(n).ok())
        .and_then(Pid::from_raw)
        .is_some_and(|pid| test_kill_process(pid) != Err(rustix::io::Errno::SRCH))
}

fn remove(root: &Path, name: &str) -> Result<()> {
    match fs::remove_file(root.join(name)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(writing(root, e)),
    }
}

fn active(v: &Value) -> bool {
    v["cleanup"] != true && v["deadline"].as_f64().is_some_and(|d| d > now())
}

impl Store {
    pub(super) fn ids(&self) -> Result<Vec<String>> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.into()),
        };
        let mut ids = vec![];
        for entry in entries {
            let name = entry?.file_name();
            let Some(id) = name.to_str().and_then(|s| s.strip_suffix(".json")) else {
                continue;
            };
            if signals::validate(id).is_ok() {
                ids.push(id.to_owned());
            }
        }
        ids.sort();
        Ok(ids)
    }

    pub(crate) fn list(&self, caller: &Value) -> Result<()> {
        let _lock = self.lock(None)?;
        for id in self.ids()? {
            let v = json(&self.dir.join(format!("{id}.json")))?;
            let visible =
                caller["workspace"] == v["owner"] || caller["workspace"] == v["workspace"];
            if visible && active(&v) && !self.dir.join(format!("{id}.answer")).try_exists()? {
                println!("{}", signals::line(&v));
            }
        }
        Ok(())
    }

    pub(crate) fn answer(&self, caller: &Value, id: &str, text: &str, to_user: bool) -> Result<()> {
        let _lock = self.lock(None)?;
        let path = self.dir.join(format!("{}.json", signals::validate(id)?));
        let mut v = json(&path)?;
        if !active(&v) {
            return Err(Error::Invalid("question is missing or expired"));
        }
        if caller["workspace"] != v["owner"] {
            return Err(Error::Invalid(
                "only the owner architect workspace may answer",
            ));
        }
        if !alive(&v) {
            return Err(Error::Invalid("asker is gone"));
        }
        let answer = path.with_extension("answer");
        if answer.try_exists()? {
            return Err(Error::Invalid("question already answered"));
        }
        if to_user {
            return Err(Error::Invalid(
                "ask the user in the architect's pane and answer with plain orch-signal answer",
            ));
        }
        if text.trim().is_empty() {
            return Err(Error::Invalid("answer text is required"));
        }
        if v["agent"] == "codex" {
            v["resume_answer"] = text.into();
            self.save(&path, &v.to_string())?;
        }
        self.save(&answer, text)
    }

    pub(super) fn clear(&self, id: &str, mut v: Value) -> Result<bool> {
        let retain =
            self.panel.join(format!("{id}.md")).try_exists()? || v["resume_answer"].is_string();
        if retain && !v.is_null() {
            v["cleanup"] = true.into();
            self.save(&self.dir.join(format!("{id}.json")), &v.to_string())?;
        } else {
            remove(&self.dir, &format!("{id}.json"))?;
            self.clear_panel(id)?;
        }
        remove(&self.dir, &format!("{id}.answer"))?;
        remove(&self.panel, &format!("{id}.remind"))?;
        Ok(!retain)
    }

    pub(crate) fn clear_panel(&self, id: &str) -> Result<()> {
        for suffix in ["md", "asker-pane", "answer", "answer.seen", "opening"] {
            remove(&self.panel, &format!("{id}.{suffix}"))?;
        }
        if !self.panel.exists() {
            return Ok(());
        }
        for entry in fs::read_dir(&self.panel)? {
            let name = entry?.file_name();
            let text = name.to_string_lossy();
            if text
                .strip_prefix(&format!("{id}."))
                .is_some_and(|s| s.contains(".answer."))
            {
                remove(&self.panel, &text)?;
            }
        }
        Ok(())
    }
}
