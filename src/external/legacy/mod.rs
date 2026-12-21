mod map;
use crate::{
    domain::{
        legacy::{Error, Result, Rules},
        settings,
    },
    external::setup::child::capture_command,
};
pub(crate) use map::map;
use std::{
    env, fs,
    path::Path,
    time::{Duration, Instant},
};
use subprocess::Exec;
pub(crate) fn variable(key: &str) -> Option<String> {
    env::var(key).ok().filter(|s| !s.is_empty())
}

struct Session(Instant);
impl Session {
    fn run(&self, cmd: Exec, input: Vec<u8>, seconds: u64) -> Result<Vec<u8>> {
        let left = self
            .0
            .checked_duration_since(Instant::now())
            .ok_or_else(|| Error::Invalid("scan deadline exceeded".into()))?;
        let out = capture_command(cmd.stdin(input), left.min(Duration::from_secs(seconds)))?;
        if !out.status.success() {
            let message = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let code = out
                .status
                .code()
                .and_then(|n| u8::try_from(n).ok())
                .unwrap_or(1);
            return Err(Error::Process { code, message });
        }
        Ok(out.stdout)
    }
    fn git(&self, repo: &str, args: &[&str]) -> Result<String> {
        let out = self.run(git(repo).args(args), vec![], 60)?;
        String::from_utf8(out).map_err(|e| Error::Invalid(e.to_string()))
    }
    fn rules(&self, label: &str, text: &str, repo: Option<&str>) -> Result<Option<Rules>> {
        let mut values = settings::repo(label, text, false)?;
        if let Some(path) = repo {
            let dir = self.git(
                path,
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            )?;
            if let Some(main) = Path::new(dir.trim())
                .parent()
                .and_then(Path::to_str)
                .filter(|p| *p != path)
            {
                self.personal(main, &mut values)?;
            }
            self.personal(path, &mut values)?;
        }
        values.extend(settings::exports(|k| env::var(k).ok()));
        let get = |key: &str| values.get(key).map_or("", String::as_str);
        Rules::parse(get("ORCH_LEGACY_RULES"), get("ORCH_LEGACY_EXEMPT"))
    }
    fn personal(&self, repo: &str, values: &mut settings::Values) -> Result<()> {
        let name = ".orchestration.local.toml";
        let path = Path::new(repo).join(name);
        if !path.try_exists()? {
            return Ok(());
        }
        if !self.git(repo, &["ls-files", "--", name])?.is_empty() {
            return Err(Error::Invalid(format!(
                "{} is tracked by git; it is personal. Run: git -C {repo} rm --cached {name} and add {name} to .gitignore",
                path.display()
            )));
        }
        values.extend(settings::repo(
            &path.to_string_lossy(),
            &fs::read_to_string(&path)?,
            true,
        )?);
        Ok(())
    }
}
fn git(repo: &str) -> Exec {
    Exec::cmd("git")
        .args(["-C", repo])
        .env("GIT_TERMINAL_PROMPT", "0")
}

mod scan;
pub(crate) use scan::scan;
