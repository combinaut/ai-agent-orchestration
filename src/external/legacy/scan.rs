use super::{Duration, Error, Exec, Instant, Path, Result, Session, fs, variable};
use crate::domain::legacy::diff::Hits;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;
mod files;

fn encode(raw: &str) -> String {
    const SET: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');
    utf8_percent_encode(raw, SET).to_string()
}
fn too_large(error: &Error) -> bool {
    let text = error.to_string().to_lowercase();
    [
        "too_large",
        "too large",
        "exceeded the maximum number of files",
    ]
    .iter()
    .any(|s| text.contains(s))
}
impl Session {
    fn gh(&self, args: &[&str]) -> Result<String> {
        let raw = self.run(Exec::cmd("gh").args(args), vec![], 30)?;
        String::from_utf8(raw).map_err(|e| Error::Invalid(e.to_string()))
    }
    fn clone_for(&self, repo: &str) -> Option<String> {
        let home = variable("HOME")?;
        let data = fs::read(Path::new(&home).join(".claude/coordinator/open-work.json")).ok()?;
        let saved: Value = serde_json::from_slice(&data).ok()?;
        let suffix = format!("github.com/{repo}").to_lowercase();
        saved["clones"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .find(|path| {
                self.git(path, &["remote", "get-url", "origin"])
                    .is_ok_and(|url| {
                        url.trim()
                            .trim_end_matches('/')
                            .trim_end_matches(".git")
                            .replace(':', "/")
                            .to_lowercase()
                            .ends_with(&suffix)
                    })
            })
            .map(str::to_owned)
    }
    fn committed(&self, repo: &str, base: &str) -> Result<String> {
        let endpoint = format!(
            "repos/{repo}/contents/.orchestration.toml?ref={}",
            encode(base)
        );
        match self.gh(&[
            "api",
            "-H",
            "Accept: application/vnd.github.raw+json",
            &endpoint,
        ]) {
            Err(e) if e.to_string().contains("HTTP 404") => Ok(String::new()),
            result => result,
        }
    }
}
pub(crate) fn scan(repo: &str, number: &str, limit: &str) -> Result<()> {
    let id = number
        .parse::<u64>()
        .map_err(|_| {
            Error::Invalid(format!(
                "invalid literal for int() with base 10: '{number}'"
            ))
        })?
        .to_string();
    let session = Session(Instant::now() + Duration::from_secs(180));
    let pr = view(&session, repo, &id)?;
    let base = pr["baseRefName"]
        .as_str()
        .ok_or_else(|| Error::Invalid("'baseRefName'".into()))?;
    let text = session.committed(repo, base)?;
    let label = format!("{repo}@{base}:.orchestration.toml");
    let Some(rules) = session.rules(&label, &text, session.clone_for(repo).as_deref())? else {
        eprintln!(
            "legacy-scan: {repo}@{base} has no [[legacy.rules]] in its repo settings; nothing to scan"
        );
        return Ok(());
    };
    let mut hits = Hits::new(&rules);
    match session.gh(&["pr", "diff", &id, "-R", repo]) {
        Ok(diff) => hits.diff(&diff)?,
        Err(e) if too_large(&e) => files::fallback(&session, &mut hits, repo, &id, &pr, limit)?,
        Err(e) => return Err(e),
    }
    print!("{}", hits.text);
    Ok(())
}

fn view(session: &Session, repo: &str, id: &str) -> Result<Value> {
    let raw = session.gh(&[
        "pr",
        "view",
        id,
        "-R",
        repo,
        "--json",
        "baseRefName,headRefOid,headRepository,headRepositoryOwner",
    ])?;
    let pr: Value = serde_json::from_str(&raw)?;
    Ok(pr)
}
