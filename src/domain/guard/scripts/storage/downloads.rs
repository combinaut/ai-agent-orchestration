use super::{Facts, Path, Stage, Storage, join};
use crate::domain::guard::{Denial, Scan, scripts::files};
use std::rc::Rc;

#[derive(Default)]
pub(super) struct Written {
    pub(super) text: Option<Vec<String>>,
    url: Option<Rc<str>>,
}

impl Storage {
    fn record(&mut self, f: &dyn Facts, cwd: &Path, s: &Stage, url: &str) {
        let url: Rc<str> = Rc::from(url);
        let redirects = files::targets(s);
        let names = redirects.iter().map(|(path, _)| path.as_str());
        for name in names.chain(s.destinations()) {
            let key = self.key(f, cwd, name);
            self.written.entry(key).or_default().url = Some(Rc::clone(&url));
        }
    }

    pub(in crate::domain::guard::scripts) fn check_download(
        &self,
        scan: &mut Scan<'_>,
        cwd: &Path,
        s: &mut Stage,
        context: Option<(u8, bool)>,
    ) -> Denial {
        let input = redirected_script(s);
        let name = input
            .or_else(|| s.interpreter_file())
            .or_else(|| s.script().map(|(path, _)| path))?;
        let key = self.key(scan.facts, cwd, name);
        let written = self.written.get(&key)?;
        let url = written.url.as_ref()?;
        scan.download.get_or_insert_with(|| url.to_string());
        if input.is_some() && written.text.is_none() && !s.xargs {
            s.input_error = None;
        }
        let (depth, strict) = context?;
        scan.check(&s.arguments()?, cwd, depth + 1, strict)
    }

    pub(in crate::domain::guard::scripts) fn write(
        &mut self,
        f: &dyn Facts,
        cwd: &Path,
        s: &Stage,
        previous: Option<&Stage>,
    ) {
        if let Some(url) = &s.output_url {
            self.record(f, cwd, s, url);
            return;
        }
        if !matches!(s.name(), "echo" | "printf" | "tee" | "cat") {
            return;
        }
        let targets = files::targets(s);
        if targets.is_empty() {
            return;
        }
        let Some(text) = files::written_text(s, previous) else {
            return;
        };
        for (name, append) in targets {
            let key = self.key(f, cwd, name);
            let before = append
                .then(|| self.read(f, &key, false))
                .flatten()
                .unwrap_or_default();
            if std::mem::take(&mut self.unreadable) {
                continue;
            }
            if s.name() == "printf" || previous.is_some_and(|p| p.name() == "printf") {
                self.formatted.insert(key.clone());
            } else if !append {
                self.formatted.remove(&key);
            }
            self.written.entry(key).or_default().text = Some(join(&before, &text));
        }
    }
}

fn redirected_script(s: &Stage) -> Option<&str> {
    if !s.input() && !crate::domain::guard::shell::interpreter::reads_stdin(s) {
        return None;
    }
    match s.redirects.as_slice() {
        [(op, path)] if op == "<" && !path.is_empty() && s.doc.is_none() => Some(path),
        _ => None,
    }
}
