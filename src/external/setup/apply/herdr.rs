use super::{Error, Facts, Path, PathBuf, System, Writer, check, child, fs, parent, run};
mod action;
use crate::external::sidebar::{clear_pending, pending_sidebar};
use action::action;

fn bin(facts: &Facts) -> PathBuf {
    super::super::herdr_binary(&facts.layout.home)
}

pub(super) fn call(facts: &Facts, args: &[&str]) -> Result<(), Error> {
    run(&bin(facts), args).map(drop)
}

fn remove_radar(facts: &Facts, verb: &str) -> Result<(), Error> {
    action(facts, "hhdebb.herdr-radar", "unconfigure")?;
    call(facts, &["plugin", verb, "hhdebb.herdr-radar"])?;
    action(facts, "combinaut.agents", "configure")
}

fn pending(facts: &Facts) -> PathBuf {
    pending_sidebar(&facts.layout.orch)
}

fn mark_pending(facts: &Facts) -> Result<(), Error> {
    let path = pending(facts);
    if !path.try_exists()? {
        fs::File::create_new(path)?;
    }
    Ok(())
}

impl Writer<'_> {
    pub(super) fn plugin(&mut self, path: &Path) -> Result<(), Error> {
        let facts = self.facts;
        let start = path.ends_with("agents-plugin")
            && facts.integration.sidebar == Sidebar::Ready
            && call(facts, &["workspace", "list"]).is_ok();
        if start {
            mark_pending(facts)?;
        }
        self.link_popup(
            path,
            |f, p| call(f, &["plugin", "link", &p.to_string_lossy()]),
            Self::reload,
        )?;
        if start {
            self.start_sidebar(false)?;
        }
        Ok(())
    }

    pub(super) fn start_sidebar(&mut self, retire: bool) -> Result<(), Error> {
        let facts = self.facts;
        mark_pending(facts)?;
        if let Err(error) = action(facts, "combinaut.agents", "start") {
            self.notice = Some(format!(
                "Sidebar starts the next time Herdr starts ({error})"
            ));
            return Ok(());
        }
        clear_pending(&pending(facts))?;
        if retire {
            remove_radar(facts, "unlink")?;
        }
        Ok(())
    }

    pub(super) fn install_runtime(&mut self, p: &Path) -> Result<(), Error> {
        fs::create_dir_all(parent(p)?)?;
        let dir = tempfile::tempdir()?;
        let script = dir.path().join("install");
        child::timed("curl", child::DOWNLOAD, |cmd| {
            cmd.args([
                "-fsSL",
                "https://herdr.dev/install.sh",
                "-o",
                &script.to_string_lossy(),
            ])
        })
        .map_err(Error::from)
        .and_then(|output| check("curl", &output))
        .map_err(|e| Error::Probe(format!("cannot download Herdr installer. {e}")))?;
        if script.metadata()?.len() == 0 {
            return Err(Error::Probe("empty installer".into()));
        }
        let result = child::timed("/bin/sh", child::DOWNLOAD, |c| {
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
            && let Err(error) = run(&cache, &["-f", &parent(p)?.to_string_lossy()])
        {
            self.notice = Some(format!(
                "Font installed. Run fc-cache -f to refresh the cache ({error})"
            ));
        }
        Ok(())
    }
}

use crate::domain::setup::{Sidebar, quote};
use std::io::{self, BufRead, Write};

pub(crate) fn radar_choice(facts: &Facts, terminal: bool) -> Result<(), Error> {
    if pending(facts).try_exists()? {
        return Ok(());
    }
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

#[cfg(test)]
mod font_test;
