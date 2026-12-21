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
use reasons::{BROAD_KILL, SEARCH_ROOT};
use shell::Stage;
use std::path::{Path, PathBuf};

pub(crate) enum Content {
    Missing,
    Special,
    Text(String),
}
pub(crate) trait Facts {
    fn home(&self) -> PathBuf;
    fn variable(&self, key: &str) -> Option<String>;
    fn directory(&self, path: &Path) -> Option<PathBuf>;
    fn file(&self, path: &Path, limit: u64) -> Content;
    fn git(&self, cwd: &Path, opts: &[&str], args: &[&str]) -> String;
    fn big(&self, root: &Path) -> Result<bool, String>;
    fn expired(&self) -> bool;
}
type Denial = Option<String>;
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
    reason.map_or(Ok(()), |reason| Err(GuardError::Denied(reason)))
}
struct Scan<'a> {
    facts: &'a dyn Facts,
    left: usize,
}
impl Scan<'_> {
    fn check(&mut self, raw: &str, cwd: &Path, depth: u8, strict: bool) -> Denial {
        if depth > 8 || raw.trim() == "agy -p /usage --output-format json" {
            return None;
        }
        let original = raw;
        let raw = patterns::CONTINUATION.replace_all(raw, "");
        let stages = shell::command(&raw);
        if processes::broad(&stages, 0) {
            return Some(BROAD_KILL.into());
        }
        if let Some(reason) = self.scripts(&stages, cwd, 0, &mut std::collections::HashSet::new()) {
            return Some(reason);
        }
        let mut dirs = directories::Directories::new(cwd);
        let mut pipe = Vec::new();
        for stage in &stages {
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
        None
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
        if !strict && s.wrapper.as_deref() == Some("command") && wrappers::quiet(raw) {
            return None;
        }
        let direct = wrappers::candidates(&words, s.wrapper.is_some()).find_map(|w| {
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
                let code = s.open.as_deref()?;
                shell::parse(code)?
                    .iter()
                    .find_map(|sub| self.stage(sub, cwd, code, &[], depth, strict))
            })
            .or_else(|| {
                s.subs
                    .iter()
                    .chain(&s.stdin_script)
                    .find_map(|code| self.check(code, cwd, depth + 1, strict))
            })
            .or_else(|| self.nested(s, cwd, depth, strict))
    }
    fn nested(&mut self, s: &Stage, cwd: &Path, depth: u8, strict: bool) -> Denial {
        if depth >= 3 {
            return None;
        }
        let inline = s.program();
        inline.iter().chain(&s.subs).find_map(|code| {
            let stages = shell::command(code);
            stages
                .iter()
                .find_map(|inner| self.nested_stage(inner, cwd, depth + 1, strict))
        })
    }
    fn nested_stage(&mut self, s: &Stage, cwd: &Path, depth: u8, strict: bool) -> Denial {
        let words = s.words();
        let (exe, args) = words.split_first()?;
        let name = base(exe);
        if search::check(self.facts, cwd, name, args).is_some() {
            return Some(SEARCH_ROOT.into());
        }
        self.agent(name, args, cwd, depth, strict)
            .or_else(|| self.nested(s, cwd, depth, strict))
    }
}

#[cfg(test)]
mod differential;
#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod regression;

#[cfg(test)]
mod boundaries;
