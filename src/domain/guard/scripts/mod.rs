use super::directories::Directories;
use crate::domain::guard::patterns;
mod files;
mod invocation;
mod output;
mod storage;

use super::{
    Denial, Scan, processes,
    reasons::{BROAD_KILL, PRINTF_TOO_LARGE, SCRIPT_TOO_LARGE},
    shell::{self, Stage},
};
pub(super) use invocation::shell as is_shell;
pub(super) use output::{printed, unescape};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use storage::Storage;
pub(super) const LIMIT: usize = 1024 * 1024;
const MAX_HEREDOCS: usize = 512;
const PRINT_LIMIT: usize = 65536;
const BUDGET: &str = "script scan budget exhausted with shell code left unchecked; split the command into smaller scripts.";

enum Source {
    Inline,
    Stdin,
    File { key: PathBuf, operand: String },
}
impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Inline => f.write_str("an inline shell program"),
            Self::Stdin => f.write_str("the stdin of a shell"),
            Self::File { operand, .. } => write!(f, "script {operand}"),
        }
    }
}
struct Program {
    source: Source,
    readings: Vec<String>,
    overflow: Option<&'static str>,
}
type Visits = HashSet<(PathBuf, u8, PathBuf)>;
impl Scan<'_> {
    pub(super) fn check_scripts(
        &mut self,
        stages: &mut [Stage],
        cwd: &Path,
        depth: u8,
        strict: bool,
    ) -> Denial {
        self.scripts(stages, cwd, 0, &mut Visits::new(), Some((depth, strict)))
    }
    fn scripts(
        &mut self,
        stages: &mut [Stage],
        cwd: &Path,
        depth: u8,
        visited: &mut Visits,
        context: Option<(u8, bool)>,
    ) -> Denial {
        if depth >= 3 {
            return None;
        }
        let mut dirs = Directories::new(cwd);
        let mut store = Storage::default();
        let mut previous = None;
        for s in stages {
            store.variables(s);
            let verdict = dirs.current.iter().find_map(|dir| {
                store.write(self.facts, dir, s, previous);
                let download = store.check_download(self, dir, s, context);
                let program = store.run(self.facts, dir, s, previous);
                let written = program.as_ref().and_then(|p| store.written(p));
                store
                    .unreadable
                    .then(|| "Cannot read the shell script safely.".into())
                    .or(download)
                    .or_else(|| self.inspect(program.as_ref()?, dir, depth, visited))
                    .or_else(|| self.check_written(written?, dir, context?))
            });
            if verdict.is_some() {
                return verdict;
            }
            previous = (s.end == shell::End::Pipe).then_some(&*s);
            dirs.advance(self.facts, s);
        }
        None
    }
    fn check_written(
        &mut self,
        readings: &[String],
        dir: &Path,
        (depth, strict): (u8, bool),
    ) -> Denial {
        let mut seen = HashSet::new();
        readings
            .iter()
            .filter(|code| seen.insert(*code))
            .find_map(|code| self.check(code, dir, depth + 1, strict))
    }

    fn inspect(&mut self, p: &Program, dir: &Path, depth: u8, visited: &mut Visits) -> Denial {
        if depth > 0
            && let Source::File { key, .. } = &p.source
            && !visited.insert((key.clone(), depth, dir.into()))
        {
            return None;
        }
        let mut seen = HashSet::new();
        let mut failure = None;
        for code in &p.readings {
            if !seen.insert(code) {
                continue;
            }
            if let Some(reason) = p.overflow.filter(|reason| code.len() > size_limit(reason)) {
                return Some(reason.into());
            }
            if self.left < code.len() || self.facts.expired() {
                return Some(BUDGET.into());
            }
            self.left -= code.len();
            let reason = self.code(code, dir, depth, &mut visited.clone());
            if reason.as_deref().is_some_and(|r| r.starts_with(BROAD_KILL)) {
                return Some(format!("{BROAD_KILL} Found inside {}.", p.source));
            }
            match reason.as_deref() {
                Some(super::TOKEN_ERROR) => failure = reason,
                Some(_) => return reason,
                None => {}
            }
        }
        failure
    }
    fn code(&mut self, code: &str, dir: &Path, depth: u8, visited: &mut Visits) -> Denial {
        let original = code;
        let code = bounded(original);
        shell::readings(code, |mut stages| {
            if stages.iter().any(|s| s.end == shell::End::Incomplete)
                || shell::failure(&stages).is_some()
            {
                stages.extend(shell::command(&code.replace(['"', '\'', '\\'], "")));
            }
            if processes::broad(&stages, 0)
                || stages
                    .iter()
                    .any(|s| processes::direct(&s.words()).is_some())
            {
                return Some(BROAD_KILL.into());
            }
            if code != original {
                return Some("Here document exceeds the shell scan limit.".into());
            }
            super::background::mark(&mut stages, self.job)
                .or_else(|| script_failure(&stages, 3))
                .or_else(|| self.scripts(&mut stages, dir, depth + 1, visited, None))
        })
    }
}

fn size_limit(reason: &str) -> usize {
    if reason == PRINTF_TOO_LARGE {
        PRINT_LIMIT
    } else {
        LIMIT
    }
}

fn script_failure(stages: &[Stage], remaining: u8) -> Denial {
    if let Some(reason) = shell::failure(stages) {
        return Some(reason);
    }
    stages.iter().flat_map(|s| &s.subs).find_map(|code| {
        let Some(next) = remaining.checked_sub(1) else {
            return Some(super::NESTING.into());
        };
        script_failure(&shell::command(code), next)
    })
}

fn bounded(code: &str) -> &str {
    let end = patterns::HEREDOC
        .captures_iter(code)
        .find(|m| m[1].chars().count() > 256)
        .and_then(|m| m.get(0))
        .map_or(code.len(), |m| m.start());
    let code = &code[..end];
    let cut = code
        .as_bytes()
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| *pair == b"<<")
        .nth(MAX_HEREDOCS);
    cut.map_or(code, |(i, _)| &code[..i])
}

#[cfg(test)]
mod tests;
