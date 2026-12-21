use super::{Error, Facts, Path, PathBuf, System, Writer, check, child, fs, parent, run};
use serde_json::Value;

fn bin(facts: &Facts) -> PathBuf {
    which::which("herdr").unwrap_or_else(|_| facts.layout.home.join(".local/bin/herdr"))
}

pub(super) fn call(facts: &Facts, args: &[&str]) -> Result<(), Error> {
    run(&bin(facts), args).map(drop)
}

fn action(facts: &Facts, id: &str, verb: &str) -> Result<(), Error> {
    let json = |args: &[&str]| -> Result<Value, Error> {
        serde_json::from_str(&run(&bin(facts), args)?).map_err(|e| Error::Probe(e.to_string()))
    };
    let result = json(&["plugin", "action", "invoke", &format!("{id}.{verb}")])?;
    let log = &result["result"]["log"]["log_id"];
    if log.is_null() {
        return Err(Error::Probe(format!("cannot start {id}.{verb}")));
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    while std::time::Instant::now() < deadline {
        let logs = json(&["plugin", "log", "list", "--plugin", id])?;
        let entry = logs["result"]["logs"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|v| v["log_id"] == *log);
        match entry.and_then(|v| v["status"].as_str()) {
            Some("succeeded") => return Ok(()),
            Some("running") | None => std::thread::sleep(std::time::Duration::from_millis(200)),
            _ => break,
        }
    }
    Err(Error::Probe(format!("{id}.{verb} failed or timed out")))
}

pub(super) fn retire(facts: &Facts) -> Result<(), Error> {
    action(facts, "combinaut.agents", "start")?;
    action(facts, "hhdebb.herdr-radar", "unconfigure")?;
    call(facts, &["plugin", "unlink", "hhdebb.herdr-radar"])?;
    action(facts, "combinaut.agents", "configure")
}

pub(super) fn plugin(facts: &Facts, path: &Path) -> Result<(), Error> {
    call(facts, &["plugin", "link", &path.to_string_lossy()])?;
    if path.ends_with("agents-plugin")
        && facts.integration.sidebar != crate::domain::setup::Sidebar::ManagedRadar
        && call(facts, &["workspace", "list"]).is_ok()
    {
        action(facts, "combinaut.agents", "start")?;
    }
    Ok(())
}

impl Writer<'_> {
    pub(super) fn install_runtime(&mut self, p: &Path) -> Result<(), Error> {
        fs::create_dir_all(parent(p)?)?;
        let dir = tempfile::tempdir()?;
        let script = dir.path().join("install");
        run(
            Path::new("curl"),
            &[
                "-fsSL",
                "https://herdr.dev/install.sh",
                "-o",
                &script.to_string_lossy(),
            ],
        )
        .map_err(|e| Error::Probe(format!("cannot download Herdr installer. {e}")))?;
        if script.metadata()?.len() == 0 {
            return Err(Error::Probe("empty installer".into()));
        }
        let result = child::run("/bin/sh", |c| {
            c.arg(&script).env("HERDR_INSTALL_DIR", dir.path())
        })?;
        check("Herdr installer", &result)?;
        let exe = dir.path().join("herdr");
        let version = super::super::machine::verify_version(&exe)?;
        let verb = if p.exists() { "upgraded" } else { "installed" };
        self.notice = Some(format!("Herdr {verb} ({version})"));
        self.replace(p, &fs::read(exe)?, 0o755)
    }

    pub(super) fn font(&mut self, p: &Path) -> Result<(), Error> {
        let src = self
            .facts
            .layout
            .repo
            .join("env/herdr/agents-plugin/font/HerdrSidebarIcons-Regular.ttf");
        self.replace(p, &fs::read(src)?, 0o644)?;
        if self.facts.layout.system == System::Linux
            && let Ok(cache) = which::which("fc-cache")
        {
            run(&cache, &["-f", &parent(p)?.to_string_lossy()])?;
        }
        Ok(())
    }
}
