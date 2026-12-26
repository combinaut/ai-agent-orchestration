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
mod catalog;
mod done;
mod herdr_hook;
mod install;
mod local;
mod pool;
mod tools;
pub(crate) fn ai_enabled() -> bool {
    settings::resolved().is_ok_and(|v| v["ORCH_DOCTOR_AI"] == "1")
}
pub(crate) use done::{DoneCheck, DoneState, DoneTask, verify_done};
pub(crate) use local::binding;

pub(crate) fn watcher_health() -> std::result::Result<Finding, String> {
    let paths = crate::paths::Paths::from_env().map_err(|e| e.to_string())?;
    let values = settings::resolved().map_err(|e| e.to_string())?;
    Ok(local::watcher_health(
        &values,
        &paths.orch.state("watchers"),
    ))
}
pub(crate) use advice::ask;
type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("unexpected value")]
    Invalid,
    #[error("invalid JSON")]
    Json(#[from] serde_json::Error),
    #[error("command or I/O failed")]
    Io(#[from] io::Error),
    #[error("Herdr server is not running")]
    Offline,
    #[error("timed out")]
    Timeout,
}
impl Error {
    fn label(&self) -> String {
        match self {
            Self::Io(e) if e.kind() == io::ErrorKind::NotFound => "not found".into(),
            Self::Io(e) if e.kind() == io::ErrorKind::TimedOut => "timed out".into(),
            Self::Io(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                "permission denied".into()
            }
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
        let root = variable("ORCH_HOME").map_or_else(|| home.join(".orch"), PathBuf::from);
        let values = settings::resolved().unwrap_or_default();
        let clone = crate::external::setup::repo_path().unwrap_or_else(|_| {
            variable("ORCH_INSTALL_DIR")
                .or_else(|| {
                    values
                        .get("ORCH_REPO_PATH")
                        .filter(|s| !s.is_empty())
                        .cloned()
                })
                .or_else(|| variable("ORCH_REPO_PATH"))
                .map_or_else(
                    || root.join("releases").join(env!("CARGO_PKG_VERSION")),
                    |s| {
                        s.strip_prefix("~/")
                            .map_or_else(|| PathBuf::from(&s), |p| home.join(p))
                    },
                )
        });
        Self {
            probes,
            state: root.join("state"),
            codex: variable("CODEX_HOME").map_or_else(|| home.join(".codex"), PathBuf::from),
            home,
            clone,
            values,
            deadline: Instant::now() + Duration::from_secs(180),
        }
    }
    fn output(&self, command: Exec) -> Result<std::process::Output> {
        let left = self
            .deadline
            .checked_duration_since(Instant::now())
            .ok_or(Error::Timeout)?;
        Ok(self.probes.run(
            command.stdin(subprocess::Redirection::Null),
            left.min(Duration::from_secs(8)),
        )?)
    }
    fn run(&self, command: Exec) -> Result<String> {
        let out = self.output(command)?;
        if !out.status.success() {
            return Err(io::Error::other("command failed").into());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().into())
    }
    fn herdr(&self) -> String {
        super::agents::herdr_binary(|| self.values.get("ORCH_HERDR_BIN").cloned())
    }
}
fn checked(name: &str, hint: &str, result: Result<Finding>) -> Check {
    Check {
        name: name.into(),
        hint: hint.into(),
        result: result.unwrap_or_else(|e| Finding::bad(format!("{hint} ({})", e.label()))),
    }
}
pub(crate) use pool::{inspect, kit_checks};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn error_labels_use_plain_words() {
        let json_err = serde_json::from_str::<Value>("{").unwrap_err();
        let cases = [
            (Error::Invalid, "unexpected value"),
            (Error::Json(json_err), "invalid JSON"),
            (Error::Timeout, "timed out"),
            (
                Error::Io(io::Error::from(io::ErrorKind::NotFound)),
                "not found",
            ),
            (
                Error::Io(io::Error::from(io::ErrorKind::TimedOut)),
                "timed out",
            ),
            (
                Error::Io(io::Error::from(io::ErrorKind::PermissionDenied)),
                "permission denied",
            ),
            (Error::Io(io::Error::other("x")), "command or I/O failed"),
        ];
        for (err, expected) in cases {
            assert_eq!(err.label(), expected);
        }
    }

    #[test]
    fn native_claude_matches_across_sandboxed_home() {
        let home = tempfile::tempdir().unwrap();
        let mut ctx = Context::new(Probes::default());
        ctx.home = home.path().to_path_buf();
        let native = Path::new(
            "/Users/someone/.local/share/claude/versions/bundles/2.1.358/claude.app/Contents/MacOS/claude",
        );
        assert!(ctx.native_claude(native));
        assert!(!ctx.native_claude(Path::new("/usr/local/bin/claude")));
    }
}
