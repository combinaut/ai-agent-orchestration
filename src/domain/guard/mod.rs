mod error;
mod patterns;

mod agents;
mod attribution;
mod checkout;
mod directories;
mod git;
mod processes;
mod reasons;
mod scripts;
mod search;
mod shell;
mod wrappers;

use error::GuardError;
use reasons::BROAD_KILL;
use shell::Stage;
use std::path::{Path, PathBuf};

pub(crate) enum Content {
    Missing,
    Special,
    Text(String),
}
pub(crate) trait Facts {
    fn input_error(&self) -> Option<&'static str> {
        None
    }
    fn home(&self) -> PathBuf;
    fn variable(&self, key: &str) -> Option<String>;
    fn directory(&self, path: &Path) -> Option<PathBuf>;
    fn file(&self, path: &Path, limit: u64) -> Content;
    fn git(&self, cwd: &Path, opts: &[&str], args: &[&str]) -> String;
    fn big(&self, root: &Path) -> Result<bool, String>;
    fn expired(&self) -> bool;
}
pub(crate) const DENIED: u8 = 2;
type Denial = Option<String>;
const TOKEN_ERROR: &str = "Cannot tokenize the shell command safely. Simplify it and retry.";
const UNKNOWN_INPUT: &str = "Cannot determine the commands supplied to shell stdin.";
const NESTING: &str = "Shell command nesting exceeds the scan limit.";
fn base(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or_default()
}
fn path(f: &dyn Facts, cwd: &Path, name: &str) -> PathBuf {
    if name == "~" {
        return f.home();
    }
    name.strip_prefix("~/")
        .map_or_else(|| cwd.join(name), |rest| f.home().join(rest))
}
pub(crate) fn evaluate(f: &dyn Facts, raw: &str, cwd: &Path) -> Result<(), GuardError> {
    let mut scan = Scan {
        facts: f,
        left: 512 * 1024,
    };
    let reason = scan.check(raw, cwd, 0, false);
    patterns::validate(patterns::ALL)?;
    reason
        .or_else(|| f.input_error().map(str::to_owned))
        .map_or(Ok(()), |reason| Err(GuardError::Denied(reason)))
}
struct Scan<'a> {
    facts: &'a dyn Facts,
    left: usize,
}

fn preliminary(stages: &[Stage]) -> Denial {
    if stages.iter().any(|s| s.exhausted) {
        return Some("Shell expansion exceeds the scan budget.".into());
    }
    if processes::broad(stages, 0) {
        return Some(BROAD_KILL.into());
    }
    shell::failure(stages)
}

impl Scan<'_> {
    fn check(&mut self, raw: &str, cwd: &Path, depth: u8, strict: bool) -> Denial {
        if depth > 8 {
            return Some(NESTING.into());
        }
        if raw.trim() == "agy -p /usage --output-format json" {
            return None;
        }
        if raw.contains('\0') {
            return Some("Cannot check a command containing NUL.".into());
        }
        let original = raw;
        let raw = patterns::CONTINUATION.replace_all(raw, "");
        let stages = scripts::continued(|| original, &raw);
        if let Some(reason) = preliminary(&stages) {
            return Some(reason);
        }
        let script = self.scripts(&stages, cwd, 0, &mut std::collections::HashSet::new());
        match script.as_deref() {
            None | Some(TOKEN_ERROR) => self
                .stages(&stages, cwd, original, depth, strict)
                .or(script),
            _ => script,
        }
    }
    fn stages(
        &mut self,
        stages: &[Stage],
        cwd: &Path,
        original: &str,
        depth: u8,
        strict: bool,
    ) -> Denial {
        let mut dirs = directories::Directories::new(cwd);
        let mut pipe = Vec::new();
        for stage in stages {
            let words = stage.words();
            let verdict = dirs
                .current
                .iter()
                .find_map(|dir| self.stage(stage, dir, original, &pipe, depth, strict));
            if verdict.is_some() {
                return verdict;
            }
            dirs.advance(self.facts, stage);
            if stage.end == shell::End::Pipe {
                pipe.push(words);
            } else {
                pipe.clear();
            }
        }
        stages
            .iter()
            .find_map(|stage| stage.input_error.map(str::to_owned))
    }
    fn stage(
        &mut self,
        s: &Stage,
        cwd: &Path,
        raw: &str,
        pipe: &[Vec<&str>],
        depth: u8,
        strict: bool,
    ) -> Denial {
        let words = s.words();
        if s.end == shell::End::Incomplete {
            return attribution::fallback(&patterns::CONTINUATION.replace_all(raw, ""));
        }
        if depth == 0 && !strict && s.wrapper.as_deref() == Some("command") && wrappers::quiet(raw)
        {
            return None;
        }
        let direct = s.candidates(&words).find_map(|w| {
            let (exe, args) = w.split_first()?;
            match base(exe) {
                "git" => git::check(self.facts, cwd, args, raw, pipe),
                "pkill" | "killall" => processes::direct(w),
                "rg" | "fd" | "find" => search::check(self.facts, cwd, base(exe), args),
                "herdr" | "pi" | "agy" | "agent" | "cursor" | "cursor-agent" => {
                    self.agent(base(exe), args, cwd, depth, strict)
                }
                _ => attribution::github(self.facts, cwd, w, raw),
            }
        });
        direct
            .or_else(|| {
                s.subs
                    .iter()
                    .chain(&s.stdin_script)
                    .find_map(|code| self.check(code, cwd, depth + 1, strict))
            })
            .or_else(|| self.nested(s, cwd, depth, strict))
    }
    fn nested(&mut self, s: &Stage, cwd: &Path, depth: u8, strict: bool) -> Denial {
        let program = s.program()?;
        if depth >= 3 {
            let stages = shell::command(&program);
            if let Some(reason) = shell::failure(&stages) {
                return Some(reason);
            }
            return stages
                .iter()
                .any(|inner| !inner.subs.is_empty() || inner.program().is_some())
                .then(|| NESTING.into());
        }
        self.check(&program, cwd, depth + 1, strict)
    }
}
#[cfg(test)]
use reasons::SEARCH_ROOT;
#[cfg(test)]
mod differential;
#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod regression;

#[cfg(test)]
mod boundaries;
