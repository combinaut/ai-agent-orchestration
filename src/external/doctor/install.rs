use super::{Context, Duration, Exec, Finding, Path, fs};
use crate::{domain::update::CURRENT, external::update};
use std::os::unix::fs::PermissionsExt;

fn branch_finding(branch: &str) -> Finding {
    if branch.starts_with("heads/trial-") || branch.starts_with("trial-") {
        return Finding::bad(format!(
            "This copy is on {branch}. Run the same install line again to update the trial."
        ));
    }
    let label = if branch == "HEAD" {
        "no branch".into()
    } else {
        format!("branch {branch}")
    };
    Finding::bad(format!(
        "This copy is on {label}, not main, so it cannot be updated here."
    ))
}

impl Context {
    pub(super) fn install(&self) -> Finding {
        if let Some(result) = update::doctor_offer() {
            return self.release_finding(result);
        }
        if self.values.is_empty()
            && super::variable("ORCH_INSTALL_DIR").is_none()
            && super::variable("ORCH_REPO_PATH").is_none()
        {
            return Finding::bad("Fix settings to identify the installed clone.");
        }
        self.inspect_clone(None)
            .unwrap_or_else(|e| Finding::bad(format!("Could not check for updates: {e}")))
    }
    fn release_finding(&self, result: std::io::Result<update::Offer>) -> Finding {
        let offer = match result {
            Ok(offer) => offer,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                return Finding::bad("An update is already running.");
            }
            Err(e) => return Finding::bad(format!("Could not check for updates: {e}")),
        };
        if let Some(release) = offer.release {
            if release.version() == CURRENT {
                return Finding::bad("Setup is not finished. Run orch update apply.");
            }
            let mut message = format!(
                "Update available: {CURRENT} → {}. Open the Update tab.",
                release.tag_name
            );
            if let Some(notice) = offer.notice {
                message.push(' ');
                message.push_str(&notice);
            }
            return Finding::bad(message);
        }
        let base = offer.notice.as_deref().unwrap_or(update::CURRENT);
        if offer.manual {
            return Finding::bad(base);
        }
        self.inspect_clone(Some(base))
            .unwrap_or_else(|e| Finding::bad(format!("{base} Clone check failed: {e}")))
    }
    fn git_limit(&self, seconds: u64) -> Duration {
        Duration::from_secs(seconds).min(
            self.deadline
                .saturating_duration_since(super::Instant::now()),
        )
    }
    fn git(&self, args: &[&str]) -> std::result::Result<String, String> {
        let cmd = Exec::cmd("git")
            .arg("-C")
            .arg(&self.clone)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(subprocess::Redirection::Null);
        let seconds = if args[0] == "fetch" { 60 } else { 15 };
        let out = self.probes.run(cmd, self.git_limit(seconds)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::TimedOut {
                "git took too long".into()
            } else {
                e.to_string()
            }
        })?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).trim().into());
        }
        let text = String::from_utf8_lossy(&out.stderr);
        let reason = text
            .lines()
            .find(|s| s.starts_with("fatal: ") || s.starts_with("error: "))
            .or_else(|| text.lines().last())
            .unwrap_or("no reason given");
        Err(reason
            .trim_start_matches("fatal: ")
            .trim_start_matches("error: ")
            .replace(
                self.clone.to_string_lossy().as_ref(),
                "the orchestrator folder",
            ))
    }
    fn inspect_clone(&self, release_status: Option<&str>) -> std::result::Result<Finding, String> {
        if !self.clone.is_dir() {
            return Err("the orchestrator folder is missing".into());
        }
        let dir = self.git(&["rev-parse", "--absolute-git-dir"])?;
        let lock = Path::new(&dir).join("orch-update.lock");
        if lock.exists()
            && fs::File::open(lock)
                .map_err(|e| e.to_string())?
                .try_lock()
                .is_err()
        {
            return Ok(Finding::bad("An update is already running."));
        }
        let branch = self.git(&["rev-parse", "--abbrev-ref", "HEAD"])?;
        if branch != "main" {
            return Ok(branch_finding(&branch));
        }
        if !self.git(&["status", "--porcelain"])?.is_empty() {
            return Ok(Finding::bad(
                "This copy has local changes, so it cannot be updated here.",
            ));
        }
        self.upstream(release_status)
    }
    fn upstream(&self, release_status: Option<&str>) -> std::result::Result<Finding, String> {
        self.git(&["fetch", "--quiet"])?;
        let refs = self.git(&["rev-parse", "HEAD", "@{u}"])?;
        let (head, tip) = refs.split_once('\n').ok_or("no upstream")?;
        if head != tip && self.git(&["rev-list", "--count", &format!("{tip}..{head}")])? != "0" {
            return Ok(Finding::bad(
                "This copy has its own commits, so it cannot be updated here.",
            ));
        }
        let n = if head == tip {
            0
        } else {
            self.changes(&format!("{head}..{tip}"))?
        };
        let status = release_status.unwrap_or(update::CURRENT);
        if n == 0 {
            return Ok(Finding::good(status));
        }
        let noun = if n == 1 { "change" } else { "changes" };
        let drift = format!("Clone is {n} unreleased {noun} behind upstream.");
        Ok(Finding::good(if release_status.is_some() {
            format!("{status} {drift}")
        } else {
            drift
        }))
    }
    fn changes(&self, range: &str) -> std::result::Result<usize, String> {
        let chrome = self
            .state
            .join("pr-tabs/pr-tabs-host")
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        let mut args = vec![
            "log",
            "--full-history",
            "--simplify-merges",
            "--date-order",
            "--diff-merges=first-parent",
            "--diff-filter=ACDMRTUXB",
            "--no-renames",
            "--no-patch",
            "--no-show-signature",
            "--format=%H",
            range,
            "--",
        ];
        args.extend(
            include_str!("../../../install-paths")
                .lines()
                .filter(|s| !s.starts_with('#'))
                .filter_map(|s| s.split_once(' '))
                .filter(|(kind, _)| chrome || *kind != "chrome")
                .map(|(_, path)| path),
        );
        Ok(self.git(&args)?.lines().count())
    }
}
