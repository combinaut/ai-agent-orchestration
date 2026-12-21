use super::{Duration, Error, Exec, Instant, Path, Result, Rules, Session, fs, variable};
use crate::domain::legacy::diff::Hits;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;
mod admission;
mod files;
#[cfg(test)]
mod tests;

type Read<'a> = dyn Fn(&[&str]) -> Result<String> + 'a;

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
    fn clone_for(&self, repo: &str) -> Option<String> {
        let root = crate::external::paths::Paths::from_env().ok()?.orch;
        let data = fs::read(root.state("open-work").join("open-work.json")).ok()?;
        let saved: Value = serde_json::from_slice(&data).ok()?;
        let remote=regex::Regex::new(r"(?i)^(?:[a-z][a-z0-9+.-]*://(?:[^@/\s]+@)?github\.com(?::[0-9]+)?/|(?:[^@/\s]+@)?github\.com:/?)([^/\s]+/[^/\s]+?)(?:\.git)?/?$").ok()?;
        saved["clones"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .find(|path| {
                self.git(path, &["remote", "get-url", "origin"])
                    .is_ok_and(|url| {
                        remote
                            .captures(url.trim())
                            .is_some_and(|c| c[1].eq_ignore_ascii_case(repo))
                    })
            })
            .map(str::to_owned)
    }
}

fn committed(gh: &Read<'_>, repo: &str, base: &str) -> Result<String> {
    let endpoint = format!(
        "repos/{repo}/contents/.orchestration.toml?ref={}",
        encode(base)
    );
    match gh(&[
        "api",
        "-H",
        "Accept: application/vnd.github.raw+json",
        &endpoint,
    ]) {
        Err(e) if e.to_string().contains("HTTP 404") => Ok(String::new()),
        Ok(text) if text.trim().is_empty() => Ok(String::new()),
        result => result,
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
    let text = scan_text(repo, &id, limit, &|args| session.gh(args), |label, text| {
        session.rules(label, text, session.clone_for(repo).as_deref())
    })?;
    print!("{text}");
    Ok(())
}

fn scan_text(
    repo: &str,
    id: &str,
    limit: &str,
    gh: &Read<'_>,
    rules: impl FnOnce(&str, &str) -> Result<Option<Rules>>,
) -> Result<String> {
    let pr = view(gh, repo, id)?;
    let base = pr["baseRefName"]
        .as_str()
        .ok_or_else(|| Error::Invalid("'baseRefName'".into()))?;
    let text = committed(gh, repo, base)?;
    let label = format!("{repo}@{base}:.orchestration.toml");
    let Some(rules) = rules(&label, &text)? else {
        eprintln!(
            "legacy-scan: {repo}@{base} has no [[legacy.rules]] in its repo settings; nothing to scan"
        );
        return Ok(String::new());
    };
    let mut hits = Hits::new(&rules);
    match gh(&["pr", "diff", id, "-R", repo]) {
        Ok(diff) if diff.trim().is_empty() => {
            return Err(Error::Invalid("gh empty response".into()));
        }
        Ok(diff) => hits.diff(&diff)?,
        Err(e) if too_large(&e) => files::fallback(gh, &mut hits, repo, id, &pr, limit)?,
        Err(e) => return Err(e),
    }
    Ok(hits.text)
}

fn view(gh: &Read<'_>, repo: &str, id: &str) -> Result<Value> {
    let raw = gh(&[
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
