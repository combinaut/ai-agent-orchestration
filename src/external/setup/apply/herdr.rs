use super::{Error, Facts, Path, PathBuf, System, Writer, check, child, fs, parent, run};
use serde_json::Value;

fn bin(facts: &Facts) -> PathBuf {
    which::which("herdr").unwrap_or_else(|_| facts.layout.home.join(".local/bin/herdr"))
}

pub(super) fn call(facts: &Facts, args: &[&str]) -> Result<(), Error> {
    run(&bin(facts), args).map(drop)
}

pub(super) fn action(facts: &Facts, id: &str, verb: &str) -> Result<(), Error> {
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
    remove_radar(facts, "unlink")
}
fn remove_radar(facts: &Facts, verb: &str) -> Result<(), Error> {
    action(facts, "hhdebb.herdr-radar", "unconfigure")?;
    call(facts, &["plugin", verb, "hhdebb.herdr-radar"])?;
    action(facts, "combinaut.agents", "configure")
}

pub(super) fn plugin(facts: &Facts, path: &Path) -> Result<(), Error> {
    let start = path.ends_with("agents-plugin")
        && facts.integration.sidebar == crate::domain::setup::Sidebar::Ready
        && call(facts, &["workspace", "list"]).is_ok();
    if start {
        mark_pending(facts)?;
    }
    call(facts, &["plugin", "link", &path.to_string_lossy()])?;
    if start {
        start_sidebar(facts)?;
    }
    Ok(())
}

fn pending(facts: &Facts) -> PathBuf {
    facts.layout.orch.join("setup/journal/pending-sidebar")
}

fn mark_pending(facts: &Facts) -> Result<(), Error> {
    let path = pending(facts);
    if !path.try_exists()? {
        fs::File::create_new(path)?;
    }
    Ok(())
}

pub(super) fn start_sidebar(facts: &Facts) -> Result<(), Error> {
    mark_pending(facts)?;
    action(facts, "combinaut.agents", "start")?;
    fs::remove_file(pending(facts))?;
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

use crate::domain::setup::{Sidebar, quote};
use std::io::{self, BufRead, Write};

pub(crate) fn radar_choice(facts: &Facts, terminal: bool) -> Result<(), Error> {
    let verb = match facts.integration.sidebar {
        Sidebar::LocalRadar => "unlink",
        Sidebar::GithubRadar => "uninstall",
        _ => return Ok(()),
    };
    let interactive = terminal
        && super::variable("CI").is_none()
        && super::variable("ORCH_INSTALL_PROGRESS").as_deref() != Some("1");
    if confirm(
        interactive,
        &mut io::stdin().lock(),
        &mut io::stdout().lock(),
        &quote(&bin(facts)),
        verb,
    )? {
        remove_radar(facts, verb)?;
    }
    Ok(())
}

fn confirm(
    interactive: bool,
    input: &mut impl BufRead,
    out: &mut impl Write,
    bin: &str,
    verb: &str,
) -> io::Result<bool> {
    if interactive {
        write!(out, "Remove Radar now? [no] ")?;
        out.flush()?;
        let mut reply = String::new();
        input.read_line(&mut reply)?;
        if matches!(reply.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            return Ok(true);
        }
    }
    writeln!(
        out,
        "To remove Radar run {bin} plugin action invoke hhdebb.herdr-radar.unconfigure and after it succeeds run {bin} plugin {verb} hhdebb.herdr-radar"
    )?;
    Ok(false)
}

#[test]
fn ask_once_and_default_to_keep() {
    for (tty, reply, remove) in [
        (true, "Yes\n", true),
        (true, "no\n", false),
        (true, "\n", false),
        (false, "yes\n", false),
    ] {
        let mut out = vec![];
        assert_eq!(
            confirm(tty, &mut reply.as_bytes(), &mut out, "herdr", "unlink").unwrap(),
            remove
        );
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.matches("Remove Radar now?").count(), usize::from(tty));
        assert_eq!(
            text.contains("unconfigure and after it succeeds run herdr plugin unlink"),
            !remove
        );
    }
}
