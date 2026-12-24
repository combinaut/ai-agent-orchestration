use super::{Options, Outcome, fail, git_text};
use crate::external::settings;
impl Options {
    pub(super) fn validate(&self) -> Outcome<()> {
        if self.concurrency == 0 || self.agent_timeout == 0 || self.timeout == 0 {
            return Err(fail(
                "--concurrency, --agent-timeout and --timeout must be at least 1",
            ));
        }
        if self.concurrency > 8 {
            return Err(fail("--concurrency must be at most 8"));
        }
        if !(1..=50).contains(&self.max_slices) {
            return Err(fail("--max-slices must be from 1 to 50"));
        }
        let head = git_text(&["rev-parse", "HEAD"]).map_err(fail)?;
        if head.trim() != self.head {
            return Err(fail(format!("HEAD is {}, not {}", head.trim(), self.head)));
        }
        let dirty = git_text(&["status", "--porcelain", "--untracked-files=all"]).map_err(fail)?;
        if let Some(line) = dirty.lines().next() {
            return Err(fail(format!("the tree is not clean; commit first: {line}")));
        }
        Ok(())
    }
    pub(super) fn models(&self) -> Outcome<(String, String)> {
        let v = settings::values().map_err(fail)?;
        let default = if v["ORCH_PROVIDERS"].split(',').any(|p| p == "codex") {
            "codex"
        } else {
            "claude"
        };
        let runtime = self.runtime.clone().unwrap_or_else(|| default.into());
        if let Some(model) = &self.model {
            return Ok((runtime, model.clone()));
        }
        if runtime == "claude" {
            let tiers = v["ORCH_CLAUDE_TIERS"]
                .split(',')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            let name = if tiers.contains(&"sonnet") {
                "sonnet"
            } else {
                tiers.first().copied().unwrap_or("sonnet")
            };
            return Ok((runtime, name.into()));
        }
        let model = ["ORCH_CODEX_WORKER_MODEL", "ORCH_CODEX_SMART_MODEL"]
            .iter()
            .filter_map(|k| v.get(*k))
            .find(|m| !m.is_empty() && !m.starts_with('<'))
            .ok_or_else(|| {
                fail("set models.codex_worker or models.codex_smart for the sweep agents")
            })?;
        Ok((runtime, model.clone()))
    }
}

pub(super) fn session_timeout(raw: Option<&str>) -> Outcome<std::time::Duration> {
    let seconds = raw
        .unwrap_or("10")
        .parse::<u64>()
        .ok()
        .filter(|n| (1..=86400).contains(n))
        .ok_or_else(|| {
            fail("ORCH_HERDR_SESSION_TIMEOUT_S must be a positive integer of at most 86400")
        })?;
    Ok(std::time::Duration::from_secs(seconds))
}
#[test]
fn session_timeout_is_bounded() {
    for bad in ["abc", "0", "86401", "2147484"] {
        assert!(session_timeout(Some(bad)).is_err());
    }
    for value in [1, 120, 86400] {
        assert_eq!(
            session_timeout(Some(&value.to_string())).unwrap().as_secs(),
            value
        );
    }
}
use crate::external::reviews::records;
use std::time::Instant;
impl Options {
    pub(super) fn session(&self) -> Outcome<Option<String>> {
        let timeout = session_timeout(
            std::env::var("ORCH_HERDR_SESSION_TIMEOUT_S")
                .ok()
                .as_deref(),
        )?;
        let started = Instant::now();
        Ok(match records::worker_for(timeout) {
            Ok(id) => Some(id.session),
            Err(_) if self.no_transcripts => None,
            Err(_) if started.elapsed() >= timeout => {
                return Err(fail(format!(
                    "worker session lookup timed out after {} seconds",
                    timeout.as_secs()
                )));
            }
            Err(e) => {
                return Err(fail(format!(
                    "worker session unavailable: {e}; --no-transcripts is CI attestation only"
                )));
            }
        })
    }
}

pub(super) fn check_width(count: usize, limit: usize) -> Outcome<()> {
    if count > limit {
        return Err((
            3,
            format!(
                "{count} slices; the limit is {limit}; split the PR or set --max-slices (at most 50)"
            ),
        ));
    }
    Ok(())
}
#[test]
fn wide_plans_respect_explicit_limit() {
    use crate::domain::reviews::sweep::{Change, jobs::Brief, plan};
    for (count, limit, allowed) in [
        (26, 25, false),
        (26, 26, true),
        (50, 50, true),
        (51, 50, false),
    ] {
        let files = (0..count)
            .map(|i| Change {
                path: format!("d{i}/file"),
                old: None,
                status: 'A',
                lines: Some(1),
            })
            .collect();
        let slices = plan(files).unwrap();
        assert_eq!(slices.len(), count);
        let jobs = check_width(slices.len(), limit).map(|()| {
            Brief {
                binding: serde_json::Value::Null,
                folder: "tmp",
                big: false,
            }
            .sweep(&slices, &serde_json::Value::Null)
        });
        assert_eq!(jobs.ok().map(|v| v.len()), allowed.then_some(count * 2 + 1));
    }
}
