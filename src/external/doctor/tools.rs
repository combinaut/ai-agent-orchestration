use super::{Context, Error, Exec, Finding, Path, PathBuf, Result, Value, enabled, read};
use crate::domain::doctor::version;
use regex::Regex;
type Update = (String, Vec<String>);
fn program(name: &str) -> Option<PathBuf> {
    std::path::absolute(which::which(name).ok()?).ok()
}
fn command(binary: &Path, args: &[&str]) -> Vec<String> {
    std::iter::once(binary.to_string_lossy().into_owned())
        .chain(args.iter().map(|s| (*s).into()))
        .collect()
}
fn agy_url() -> Result<String> {
    let host = match std::env::consts::OS {
        "macos" => "darwin",
        "linux" => "linux",
        _ => return Err(Error::Invalid),
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        _ => return Err(Error::Invalid),
    };
    let suffix = if cfg!(target_env = "musl") {
        "_musl"
    } else {
        ""
    };
    Ok(format!(
        "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{host}_{arch}{suffix}.json"
    ))
}
impl Context {
    pub(super) fn version(&self, tool: &str) -> Result<Finding> {
        if tool == "agy" && self.values.is_empty() {
            return Ok(super::local::unknown());
        }
        let name = if tool == "herdr" {
            self.herdr()
        } else {
            tool.into()
        };
        let Some(binary) = program(&name) else {
            if tool == "agy" && !enabled(&self.values, "gemini") {
                return Ok(Finding::good(
                    "Gemini is disabled and agy is not installed.",
                ));
            }
            return Ok(super::pool::missing(tool));
        };
        let current = self.run(
            Exec::cmd(&binary)
                .arg("--version")
                .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true"),
        )?;
        let (latest, cmd) = self.distribution(tool, &binary)?;
        version::compare(tool, &current, &latest, cmd).ok_or(Error::Invalid)
    }
    fn release(&self, url: &str, pointer: &str) -> Result<String> {
        let raw = self.run(Exec::cmd("curl").args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "5",
            "--max-filesize",
            "1048576",
            "-A",
            "orch-doctor/1.0",
            url,
        ]))?;
        if raw.len() > 1_048_576 {
            return Err(Error::Invalid);
        }
        if pointer.is_empty() {
            return Ok(raw);
        }
        let data: Value = serde_json::from_str(&raw)?;
        data.pointer(pointer)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or(Error::Invalid)
    }
    fn resolved(&self, tool: &str, binary: &Path) -> Result<PathBuf> {
        if !binary.parent().is_some_and(|p| p.ends_with("mise/shims")) {
            return Ok(binary.canonicalize()?);
        }
        if tool != "claude" {
            return Ok(
                PathBuf::from(self.run(Exec::cmd("mise").args(["which", tool]))?).canonicalize()?,
            );
        }
        let tmp = tempfile::tempdir()?;
        let text = self.run(
            Exec::cmd(binary)
                .args(["--safe-mode", "doctor"])
                .cwd(tmp.path()),
        )?;
        let path = text
            .lines()
            .find_map(|s| s.strip_prefix("Path: ").filter(|p| p.starts_with('/')))
            .ok_or(Error::Invalid)?;
        Ok(Path::new(path).canonicalize()?)
    }
    pub(super) fn native_claude(&self, path: &Path) -> bool {
        self.home
            .join(".local/share/claude/versions")
            .canonicalize()
            .is_ok_and(|dir| path.starts_with(dir))
            || path
                .iter()
                .collect::<Vec<_>>()
                .windows(4)
                .any(|w| w == [".local", "share", "claude", "versions"])
    }
    fn distribution(&self, tool: &str, binary: &Path) -> Result<Update> {
        let path = self.resolved(tool, binary)?;
        if tool == "herdr" {
            let latest = match self
                .run(Exec::cmd(binary).args(["channel", "show"]))?
                .as_str()
            {
                "preview" => self.release("https://herdr.dev/preview.json", "/build_id")?,
                "stable" => self.release("https://herdr.dev/latest.json", "/version")?,
                _ => return Err(Error::Invalid),
            };
            return Ok((latest, command(binary, &["update", "--handoff"])));
        }
        if path.iter().any(|s| s == "Caskroom" || s == "Cellar") {
            return self.brew(&path);
        }
        if path.iter().any(|s| s == "node_modules") {
            return self.npm(tool, &path);
        }
        let latest = match tool {
            "claude" if self.native_claude(&path) => self.release(
                "https://downloads.claude.ai/claude-code-releases/latest",
                "",
            )?,
            "agy" if path == self.home.join(".local/bin/agy") => {
                self.release(&agy_url()?, "/version")?
            }
            _ => return Err(Error::Invalid),
        };
        Ok((latest, command(binary, &["update"])))
    }
    fn brew(&self, path: &Path) -> Result<Update> {
        let brew = program("brew").ok_or(Error::Invalid)?;
        let base = PathBuf::from(self.run(Exec::cmd(&brew).arg("--prefix"))?).canonicalize()?;
        let valid = Regex::new("^[a-z0-9][a-z0-9@.+-]*$").map_err(|_| Error::Invalid)?;
        for (folder, kind, key) in [
            ("Caskroom", "cask", "/version"),
            ("Cellar", "formula", "/versions/stable"),
        ] {
            let Ok(rest) = path.strip_prefix(base.join(folder)) else {
                continue;
            };
            let name = rest
                .iter()
                .next()
                .and_then(|s| s.to_str())
                .filter(|s| valid.is_match(s))
                .ok_or(Error::Invalid)?;
            let latest = self.release(
                &format!("https://formulae.brew.sh/api/{kind}/{name}.json"),
                key,
            )?;
            return Ok((
                latest,
                command(&brew, &["upgrade", &format!("--{kind}"), name]),
            ));
        }
        Err(Error::Invalid)
    }
    fn npm(&self, tool: &str, path: &Path) -> Result<Update> {
        let package = match tool {
            "claude" => "@anthropic-ai/claude-code",
            "codex" => "@openai/codex",
            _ => return Err(Error::Invalid),
        };
        let npm = program("npm").ok_or(Error::Invalid)?;
        let root = PathBuf::from(self.run(Exec::cmd(&npm).args(["root", "-g"]))?)
            .canonicalize()?
            .join(package);
        if !path.starts_with(&root)
            || serde_json::from_str::<Value>(&read(&root.join("package.json"))?)?["name"] != package
        {
            return Err(Error::Invalid);
        }
        let latest = self.release(
            &format!("https://registry.npmjs.org/{package}/latest"),
            "/version",
        )?;
        Ok((
            latest,
            command(&npm, &["install", "-g", &format!("{package}@latest")]),
        ))
    }
}
