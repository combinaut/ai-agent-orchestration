use super::{BTreeMap, Duration, Gh, Instant, Local, Path, Poll, Request, Value, github, owners};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::json;
impl Poll {
    pub(crate) fn gates(&mut self, rows: &mut BTreeMap<String, Value>, clones: &[String]) {
        let mut cache = BTreeMap::new();
        let git = Local(Instant::now() + Duration::from_secs(15));
        for pr in rows.values_mut() {
            if pr["reviewDecision"] != "APPROVED"
                || pr["baseRefName"] == pr["repository"]["defaultBranchRef"]["name"]
            {
                continue;
            }
            let repo = pr["repository"]["nameWithOwner"]
                .as_str()
                .unwrap_or_default();
            let base = pr["baseRefName"].as_str().unwrap_or_default();
            let key = (repo.to_owned(), base.to_owned());
            if cache.len() >= 100 && !cache.contains_key(&key) {
                continue;
            }
            let gates = cache
                .entry(key)
                .or_insert_with(|| self.settings(repo, base, clones, &git));
            pr["gates"] = gates.clone();
        }
    }
    fn settings(&mut self, repo: &str, base: &str, clones: &[String], git: &Local) -> Value {
        let Some(raw) = self.remote(repo, base) else {
            return Value::Null;
        };
        let Ok(mut gates) = checks(&raw) else {
            return Value::Null;
        };
        let local = clones.iter().find(|path| {
            owners::github_remotes(git, path)
                .is_ok_and(|r| r.iter().any(|v| v.eq_ignore_ascii_case(repo)))
        });
        if let Some(root) = local
            && let Ok(data) = super::super::read(
                &Path::new(root).join(".orchestration.local.toml"),
                1_048_576,
            )
        {
            let Ok(overrides) = checks(&data) else {
                return Value::Null;
            };
            gates = overrides.or(gates);
        }
        gates.unwrap_or_else(|| json!([]))
    }
    fn remote(&mut self, repo: &str, base: &str) -> Option<String> {
        let url = format!(
            "repos/{repo}/contents/.orchestration.toml?ref={}",
            utf8_percent_encode(base, NON_ALPHANUMERIC)
        );
        let args =
            ["api", "-H", "Accept: application/vnd.github.raw+json", &url].map(str::to_owned);
        let now = github::now();
        let reply = self
            .client
            .invoke(&Request {
                args: &args,
                input: None,
                deadline: now.after(self.end.left(now).min(30.)),
                base: 60.,
                jitter: github::jitter(1., 5.),
                caller: "orch-watch",
            })
            .ok()?;
        self.remaining = self.remaining.checked_sub(reply.stdout.len())?;
        if reply.code == 0 {
            return String::from_utf8(reply.stdout).ok();
        }
        reply.stderr.contains("HTTP 404").then(String::new)
    }
}
fn checks(data: &str) -> Result<Option<Value>, toml::de::Error> {
    let config: toml::Table = toml::from_str(data)?;
    Ok(config
        .get("audit")
        .and_then(|a| a.get("merge_gate_checks"))
        .map(|g| json!(g)))
}
