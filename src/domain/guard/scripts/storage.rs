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
    written: HashMap<PathBuf, Written>,
}
mod downloads;
use downloads::Written;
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
        if let Some(text) = self.written.get(key).and_then(|w| w.text.as_ref()) {
            return Some(text.clone());
        }
        let file = if direct {
            self.direct_file(f, key)
        } else {
            f.file(key, LIMIT as u64 + 4)
        };
        match file {
            Content::Text(s) if !s.contains('\0') => Some(vec![s]),
            Content::Missing => None,
            Content::Special if direct => None,
            _ => {
                self.unreadable = true;
                None
            }
        }
    }
    pub(super) fn written(&self, program: &Program) -> Option<&[String]> {
        let Source::File { key, .. } = &program.source else {
            return None;
        };
        self.written.get(key)?.text.as_deref()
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
        if s.download.is_some() {
            return None;
        }
        if s.input() {
            let readings = self.stdin(f, cwd, s, previous)?;
            let formatted = previous.is_some_and(|p| {
                p.name() == "cat"
                    && files(p)
                        .iter()
                        .any(|arg| self.formatted.contains(&self.key(f, cwd, arg)))
            });
            return Some(Program {
                source: Source::Stdin,
                readings,
                overflow: match previous.map(Stage::name) {
                    Some("cat") if !formatted => Some(SCRIPT_TOO_LARGE),
                    Some("cat" | "printf") => Some(PRINTF_TOO_LARGE),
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
    fn direct_file(&mut self, f: &dyn Facts, key: &Path) -> Content {
        const PREFIX: u64 = 65537;
        let file = f.file(key, PREFIX);
        match &file {
            Content::Text(text) if text.len() as u64 >= PREFIX - 3 && executable(text) => {
                let full = f.file(key, LIMIT as u64 + 4);
                self.unreadable |= matches!(full, Content::Special);
                full
            }
            _ => file,
        }
    }
}
