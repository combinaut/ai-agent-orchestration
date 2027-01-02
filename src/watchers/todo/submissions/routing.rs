use super::{BTreeMap, Client, Duration, Error, Path, PathBuf, Result, Status, Submission, watch};
use crate::domain::open_work::owners;
use crate::domain::settings::Values;
use std::time::Instant;
pub(super) fn live_names(files: &[PathBuf], cfg: &Values) -> Result<BTreeMap<String, String>> {
    if files.is_empty() {
        Ok(BTreeMap::new())
    } else {
        owners(cfg)
    }
}

pub(super) fn owners(cfg: &Values) -> Result<BTreeMap<String, String>> {
    let client = Client::new(cfg, Some(Instant::now() + Duration::from_secs(10)));
    owners::architects(&client)
        .map(|mut a| {
            let stable = a
                .names
                .values()
                .filter_map(|id| {
                    crate::external::status_file::stem(id).map(|name| (name, id.clone()))
                })
                .collect::<Vec<_>>();
            a.names.extend(stable);
            a.names
        })
        .map_err(|e| Error::Invalid(e.to_string()))
}
pub(in crate::watchers::todo) fn directory(
    root: &Path,
    cfg: &Values,
    key: &str,
    name: &str,
) -> PathBuf {
    if cfg[key].is_empty() {
        root.join(name)
    } else {
        PathBuf::from(&cfg[key])
    }
}
fn wait_reason(
    claude: &Path,
    cfg: &Values,
    row: &Submission,
    owner: &str,
) -> Result<Option<&'static str>> {
    let dir = crate::external::status_file::directory(claude, &cfg["ORCH_USER_TODO_STATUS_DIR"]);
    let text = watch::read(&dir.join(format!("{}.md", row.architect)), 256 * 1024)?;
    let herdr = crate::external::agents::herdr_binary(|| cfg.get("ORCH_HERDR_BIN").cloned());
    if !matches!(super::super::status::parse(&text), Status::Active(items) if items.contains(&row.text))
    {
        return Ok(Some("status item is unavailable"));
    }
    let agents = super::live::agents(&herdr);
    Ok(super::live::wait_reason(agents.as_deref(), owner))
}

impl Submission {
    pub(super) fn resolve<'a>(
        &mut self,
        path: &Path,
        names: &'a Result<BTreeMap<String, String>>,
    ) -> Result<Option<&'a str>> {
        let Ok(names) = names else {
            self.failure(path, Some("cannot reach Herdr"))?;
            return Ok(None);
        };
        let owner = names.get(&self.architect);
        if owner.is_none() {
            self.failure(
                path,
                Some("no live architect. Answer kept for delivery when the chat returns"),
            )?;
        }
        Ok(owner.map(String::as_str))
    }

    pub(super) fn send(
        &mut self,
        path: &Path,
        paths: &super::Paths,
        alert: &super::Alert,
        message: &str,
        now: i64,
    ) -> Result<()> {
        if self.other.contains_key("sending") {
            return self.failure(
                path,
                Some("Delivery uncertain. Check the asking session before cancelling."),
            );
        }
        self.other.insert("sending".into(), now.into());
        watch::atomic(path, &serde_json::to_vec(self)?)?;
        if let Err(error) = watch::send(paths, alert, message) {
            self.other.remove("sending");
            self.failure(path, Some(&format!("delivery failed: {error}")))?;
            return Err(error);
        }
        self.other.remove("sending");
        self.other.remove("failure");
        self.delivered_at = Some(now.into());
        watch::atomic(path, &serde_json::to_vec(self)?)?;
        Ok(())
    }

    pub(super) fn refresh(&mut self, path: &Path, reason: Option<&str>) -> Result<()> {
        if self.other.contains_key("sending") {
            return self.failure(
                path,
                Some("Delivery uncertain. Check the asking session before cancelling."),
            );
        }
        if reason.is_none()
            && self
                .reason()
                .is_some_and(|s| s.starts_with("delivery failed: "))
        {
            return Ok(());
        }
        self.failure(path, reason)
    }

    fn reason(&self) -> Option<&str> {
        self.other
            .get("failure")
            .and_then(serde_json::Value::as_str)
    }

    pub(super) fn failure(&mut self, path: &Path, reason: Option<&str>) -> Result<()> {
        if self.reason() == reason {
            return Ok(());
        }
        if let Some(reason) = reason {
            self.other.insert("failure".into(), reason.into());
        } else {
            self.other.remove("failure");
        }
        watch::atomic(path, &serde_json::to_vec(self)?)?;
        Ok(())
    }

    pub(super) fn waiting(
        &mut self,
        path: &Path,
        claude: &Path,
        cfg: &Values,
        owner: &str,
    ) -> Result<bool> {
        match wait_reason(claude, cfg, self, owner) {
            Ok(None) => Ok(false),
            Ok(Some(reason)) => {
                self.failure(path, Some(reason))?;
                Ok(true)
            }
            Err(error) => {
                self.failure(path, Some("cannot read status item"))?;
                Err(error)
            }
        }
    }
}
