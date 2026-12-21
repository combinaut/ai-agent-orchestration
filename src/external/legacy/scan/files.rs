use super::{Error, Exec, Hits, Result, Session, Value, encode};
use crate::domain::legacy::diff::inserted;

pub(super) fn fallback(
    session: &Session,
    hits: &mut Hits,
    repo: &str,
    id: &str,
    pr: &Value,
    limit: &str,
) -> Result<()> {
    let endpoint = format!("repos/{repo}/pulls/{id}/files?per_page=100");
    let raw = session.gh(&["api", "--paginate", &endpoint])?;
    let limit = limit
        .parse::<usize>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| {
            Error::Invalid("ORCH_LEGACY_READS_MAX must be between 1 and a positive integer".into())
        })?;
    let mut reader = Reader {
        session,
        repo,
        pr,
        limit,
        left: limit,
        base: None,
    };
    let mut count = 0;
    for page in serde_json::Deserializer::from_str(&raw).into_iter::<Vec<Value>>() {
        let page = page?;
        count += page.len();
        if count >= 3000 {
            return Err(Error::Invalid("file list capped at 3000 files".into()));
        }
        page.iter().try_for_each(|file| reader.file(hits, file))?;
    }
    Ok(())
}
struct Reader<'a> {
    session: &'a Session,
    repo: &'a str,
    pr: &'a Value,
    limit: usize,
    left: usize,
    base: Option<String>,
}
impl Reader<'_> {
    fn file(&mut self, hits: &mut Hits, file: &Value) -> Result<()> {
        let path = file["filename"]
            .as_str()
            .ok_or_else(|| Error::Invalid("'filename'".into()))?;
        let count = file["additions"].as_u64();
        let (added, reason) = if let Some(patch) = file["patch"].as_str() {
            (
                hits.add(path, patch.split('\n').filter_map(|s| s.strip_prefix('+')))?,
                "truncated patch",
            )
        } else if count.unwrap_or(0) > 0 {
            let Some(n) = self.patchless(hits, path, file)? else {
                eprintln!("legacy-scan skipped binary file {path}");
                return Ok(());
            };
            (n, "line count mismatch")
        } else {
            return Ok(());
        };
        if count.is_some_and(|c| c != added as u64) {
            return Err(Error::Invalid(format!("{reason} for {path}")));
        }
        Ok(())
    }
    fn patchless(&mut self, hits: &mut Hits, path: &str, file: &Value) -> Result<Option<usize>> {
        let status = file["status"].as_str().unwrap_or_default();
        if !matches!(
            status,
            "added" | "modified" | "renamed" | "copied" | "changed"
        ) {
            return Err(Error::Invalid(format!("no patch for {path}")));
        }
        let head = self.pr["headRefOid"].as_str().unwrap_or_default();
        let repo = match (
            self.pr["headRepositoryOwner"]["login"].as_str(),
            self.pr["headRepository"]["name"].as_str(),
        ) {
            (Some(owner), Some(name)) => format!("{owner}/{name}"),
            _ => self.repo.into(),
        };
        let Some(new) = self.read(&repo, path, head)? else {
            return Ok(None);
        };
        if status == "added" {
            return hits.add(path, new.split_terminator('\n')).map(Some);
        }
        let old_path = file["previous_filename"].as_str().unwrap_or(path);
        let base = self.merge_base(head)?;
        let Some(old) = self.read(self.repo, old_path, &base)? else {
            return Ok(None);
        };
        hits.add(path, inserted(path, &old, &new)?).map(Some)
    }
    fn merge_base(&mut self, head: &str) -> Result<String> {
        if let Some(base) = &self.base {
            return Ok(base.clone());
        }
        let name = encode(self.pr["baseRefName"].as_str().unwrap_or_default());
        let endpoint = format!("repos/{}/compare/{name}...{head}", self.repo);
        let sha = self
            .session
            .gh(&["api", &endpoint, "--jq", ".merge_base_commit.sha"])?;
        let base = sha.trim().to_owned();
        self.base = Some(base.clone());
        Ok(base)
    }
    fn read(&mut self, repo: &str, path: &str, rev: &str) -> Result<Option<String>> {
        if rev.is_empty() {
            return Err(Error::Invalid(format!("head commit unknown for {path}")));
        }
        self.left = self.left.checked_sub(1).ok_or_else(|| {
            Error::Invalid(format!(
                "more than {} file reads for files without a patch",
                self.limit
            ))
        })?;
        let encoded = path.split('/').map(encode).collect::<Vec<_>>().join("/");
        let endpoint = format!("repos/{repo}/contents/{encoded}?ref={rev}");
        let entry: Value = serde_json::from_str(&self.session.gh(&["api", &endpoint])?)?;
        self.decode(path, &entry)
    }
    fn decode(&self, path: &str, entry: &Value) -> Result<Option<String>> {
        if entry["encoding"] != "base64" || entry["size"].as_u64().unwrap_or(0) > 1_000_000 {
            return Err(Error::Invalid(format!(
                "{path} cannot be read in full (over 1000000 bytes)"
            )));
        }
        let invalid = || Error::Invalid(format!("{path} has no readable content"));
        let content = entry["content"].as_str().ok_or_else(invalid)?;
        let flag = if cfg!(target_os = "macos") {
            "-D"
        } else {
            "-d"
        };
        let bytes = self
            .session
            .run(
                Exec::cmd("/usr/bin/base64").arg(flag),
                content.as_bytes().to_vec(),
                5,
            )
            .map_err(|_| invalid())?;
        if bytes.len() > 1_000_000 {
            return Err(invalid());
        }
        Ok(String::from_utf8(bytes).ok().filter(|s| !s.contains('\0')))
    }
}
