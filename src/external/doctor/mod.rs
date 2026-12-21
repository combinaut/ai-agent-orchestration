pub(crate) use crate::external::setup::child::Probes;
use crate::{
    domain::{
        doctor::{self, Check, Finding, enabled},
        settings::{PROVIDERS, Values},
    },
    external::settings,
};
use serde_json::Value;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use subprocess::Exec;
mod advice;
pub(crate) mod batch;
pub(crate) fn ai_enabled() -> bool {
    settings::resolved().is_ok_and(|v| v["ORCH_DOCTOR_AI"] == "1")
}
mod catalog;
mod install;
mod local;
mod tools;
pub(crate) use advice::ask;
type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("ValueError")]
    Invalid,
    #[error("JSONDecodeError")]
    Json(#[from] serde_json::Error),
    #[error("OSError")]
    Io(#[from] io::Error),
    #[error("TimeoutExpired")]
    Timeout,
}
impl Error {
    fn label(&self) -> String {
        match self {
            Self::Io(e) if e.kind() == io::ErrorKind::NotFound => "FileNotFoundError".into(),
            Self::Io(e) if e.kind() == io::ErrorKind::TimedOut => "TimeoutExpired".into(),
            Self::Io(e) if e.kind() == io::ErrorKind::PermissionDenied => "PermissionError".into(),
            _ => self.to_string(),
        }
    }
}
fn variable(key: &str) -> Option<String> {
    env::var(key).ok().filter(|s| !s.is_empty())
}
fn read(path: &Path) -> Result<String> {
    if path.metadata()?.len() > 16 * 1024 * 1024 {
        return Err(Error::Invalid);
    }
    Ok(String::from_utf8_lossy(&fs::read(path)?).into_owned())
}
fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.try_exists()? {
        return Ok(vec![]);
    }
    let mut entries = fs::read_dir(dir)?
        .take(10_001)
        .map(|e| e.map(|v| v.path()))
        .collect::<io::Result<Vec<_>>>()?;
    if entries.len() > 10_000 {
        return Err(Error::Invalid);
    }
    entries.sort();
    Ok(entries)
}
struct Context {
    probes: Probes,
    home: PathBuf,
    clone: PathBuf,
    state: PathBuf,
    codex: PathBuf,
    values: Values,
    deadline: Instant,
}
impl Context {
    fn new(probes: Probes) -> Self {
        let home = PathBuf::from(variable("HOME").unwrap_or_default());
        let values = settings::resolved().unwrap_or_default();
        let clone = values
            .get("ORCH_REPO_PATH")
            .filter(|s| !s.is_empty())
            .cloned()
            .or_else(|| variable("ORCH_REPO_PATH"))
            .map_or_else(
                || home.join(".claude/ai-agent-orchestration"),
                |s| {
                    s.strip_prefix("~/")
                        .map_or_else(|| PathBuf::from(&s), |p| home.join(p))
                },
            );
        Self {
            probes,
            state: home.join(".claude/coordinator/watchers"),
            codex: variable("CODEX_HOME").map_or_else(|| home.join(".codex"), PathBuf::from),
            home,
            clone,
            values,
            deadline: Instant::now() + Duration::from_secs(180),
        }
    }
    fn run(&self, command: Exec) -> Result<String> {
        let left = self
            .deadline
            .checked_duration_since(Instant::now())
            .ok_or(Error::Timeout)?;
        let out = self.probes.run(
            command.stdin(subprocess::Redirection::Null),
            left.min(Duration::from_secs(8)),
        )?;
        if !out.status.success() {
            return Err(io::Error::other("command failed").into());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().into())
    }
    fn herdr(&self) -> String {
        variable("HERDR_BIN_PATH")
            .or_else(|| {
                self.values
                    .get("ORCH_HERDR_BIN")
                    .filter(|s| !s.is_empty())
                    .cloned()
            })
            .unwrap_or_else(|| "herdr".into())
    }
}
fn checked(name: &str, hint: &str, result: Result<Finding>) -> Check {
    Check {
        name: name.into(),
        hint: hint.into(),
        result: result.unwrap_or_else(|e| Finding::bad(format!("{hint} ({})", e.label()))),
    }
}
pub(crate) fn inspect(probes: Probes, advisor: bool, mut publish: impl FnMut(Check) -> bool) {
    let ctx = Context::new(probes);
    if !advisor
        && !local::CHECKS
            .iter()
            .all(|&(name, hint, check)| publish(checked(name, hint, check(&ctx))))
    {
        return;
    }
    for &family in PROVIDERS.iter().filter(|p| enabled(&ctx.values, p)) {
        if !publish(checked(
            &format!("{family} models"),
            &format!("Refresh the {family} CLI model list."),
            ctx.catalog(family),
        )) {
            return;
        }
    }
    for tool in ["claude", "codex", "agy", "herdr"] {
        if !publish(checked(
            &format!("{tool} version"),
            &format!("Verify the {tool} installation, updater and release source."),
            ctx.version(tool),
        )) {
            return;
        }
    }
}
