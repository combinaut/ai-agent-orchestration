use super::{
    LIMIT, PRINTF_TOO_LARGE, Program, SCRIPT_TOO_LARGE, Source, Stage,
    files::{executable, files, join, output},
};
use crate::domain::guard::patterns;
use crate::domain::guard::{Content, Facts, path};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Storage {
    pub(super) unreadable: bool,
    env: HashMap<String, String>,
    formatted: std::collections::HashSet<PathBuf>,
    written: HashMap<PathBuf, Vec<String>>,
}
impl Storage {
    pub(super) fn variables(&mut self, s: &Stage) {
        let declared = matches!(
            s.name(),
            "local" | "export" | "declare" | "typeset" | "readonly"
        );
        let vars = if declared {
            &s.args
        } else if s.args.is_empty() {
            &s.assign
        } else {
            return;
        };
        for word in vars {
            if let Some((k, v)) = word.split_once('=') {
                self.env.insert(k.into(), v.into());
            }
        }
    }
    fn key(&self, f: &dyn Facts, cwd: &Path, name: &str) -> PathBuf {
        let expanded = patterns::EXPANSION.replace_all(name, |m: &regex::Captures| {
            if &m[1] == "PWD" && !self.env.contains_key("PWD") {
                return cwd.to_string_lossy().into_owned();
            }
            self.env
                .get(&m[1])
                .cloned()
                .or_else(|| f.variable(&m[1]))
                .unwrap_or_else(|| m[0].into())
        });
        let key = path(f, cwd, &expanded);
        key.components().fold(PathBuf::new(), |mut p, c| {
            if c == std::path::Component::ParentDir {
                p.pop();
            } else {
                p.push(c);
            }
            p
        })
    }
    fn read(&mut self, f: &dyn Facts, key: &Path, direct: bool) -> Option<Vec<String>> {
        if let Some(text) = self.written.get(key) {
            return Some(text.clone());
        }
        match f.file(key, 65537) {
            Content::Text(s) if !s.contains('\0') => Some(vec![s]),
            Content::Missing => None,
            Content::Special if direct => None,
            _ => {
                self.unreadable = true;
                None
            }
        }
    }
    pub(super) fn write(&mut self, f: &dyn Facts, cwd: &Path, s: &Stage) {
        if !matches!(s.name(), "echo" | "printf" | "tee" | "cat") {
            return;
        }
        let mut targets: Vec<_> = s
            .redirects
            .iter()
            .filter(|(op, _)| matches!(op.as_str(), ">" | ">>" | ">|" | "&>" | "&>>"))
            .map(|(op, v)| (v, op.ends_with(">>")))
            .collect();
        if s.name() == "tee" {
            let append = s.args.iter().any(|a| patterns::APPEND.is_match(a));
            targets.extend(files(s).iter().map(|a| (a, append)));
        }
        if targets.is_empty() {
            return;
        }
        let Some(text) = output(s) else { return };
        for (name, append) in targets {
            let key = self.key(f, cwd, name);
            let before = append
                .then(|| self.read(f, &key, false))
                .flatten()
                .unwrap_or_default();
            if std::mem::take(&mut self.unreadable) {
                continue;
            }
            if s.name() == "printf" && !append {
                self.formatted.insert(key.clone());
            } else {
                self.formatted.remove(&key);
            }
            self.written.insert(key, join(&before, &text));
        }
    }
    pub(super) fn run(
        &mut self,
        f: &dyn Facts,
        cwd: &Path,
        s: &Stage,
        previous: Option<&Stage>,
    ) -> Option<Program> {
        if let Some(code) = s.program()
            && !(s.name() == "eval" && s.args.len() == 1)
            && !(s.name() == "ksh" && self.read(f, &self.key(f, cwd, &code), false).is_some())
        {
            return Some(Program {
                source: Source::Inline,
                readings: vec![code],
                overflow: None,
            });
        }
        if s.input() {
            let readings = self.stdin(f, cwd, s, previous)?;
            return Some(Program {
                source: Source::Stdin,
                readings,
                overflow: match previous.map(Stage::name) {
                    Some("cat") => Some(SCRIPT_TOO_LARGE),
                    Some("printf") => Some(PRINTF_TOO_LARGE),
                    _ => None,
                },
            });
        }
        self.script(f, cwd, s)
    }
    fn script(&mut self, f: &dyn Facts, cwd: &Path, s: &Stage) -> Option<Program> {
        let (name, direct) = s.script()?;
        let key = self.key(f, cwd, name);
        let readings = self.read(f, &key, direct)?;
        if direct && !readings.iter().any(|code| executable(code)) {
            return None;
        }
        Some(Program {
            overflow: Some(if self.formatted.contains(&key) {
                PRINTF_TOO_LARGE
            } else {
                SCRIPT_TOO_LARGE
            }),
            source: Source::File {
                key,
                operand: name.into(),
            },
            readings,
        })
    }
    fn stdin(
        &mut self,
        f: &dyn Facts,
        cwd: &Path,
        s: &Stage,
        previous: Option<&Stage>,
    ) -> Option<Vec<String>> {
        for (op, value) in &s.redirects {
            if op == "<<<" {
                return Some(vec![value.clone()]);
            }
            if op == "<" {
                return self.read(f, &self.key(f, cwd, value), false);
            }
        }
        let p = previous.filter(|p| p.doc.is_none())?;
        if let Some(text) = output(p) {
            return Some(text);
        }
        if p.name() != "cat" {
            return None;
        }
        let mut parts = vec![];
        for arg in files(p).iter().filter(|a| *a != "-") {
            let text = self
                .read(f, &self.key(f, cwd, arg), false)
                .unwrap_or_default();
            parts = join(&parts, &text);
            if parts.iter().any(|s| s.len() > LIMIT) {
                break;
            }
        }
        Some(parts)
    }
}
