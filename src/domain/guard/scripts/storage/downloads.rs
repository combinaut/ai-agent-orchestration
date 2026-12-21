use super::{Facts, Path, Stage, Storage, join};
use crate::domain::guard::{Denial, Scan, scripts::files};

#[derive(Default)]
pub(super) struct Written {
    pub(super) text: Option<Vec<String>>,
    url: Option<String>,
}

impl Storage {
    fn record(&mut self, f: &dyn Facts, cwd: &Path, s: &Stage, url: &str) {
        let redirects = files::targets(s);
        let names = redirects.iter().map(|(path, _)| path.as_str());
        for name in names.chain(s.destinations()) {
            let key = self.key(f, cwd, name);
            self.written.entry(key).or_default().url = Some(url.to_owned());
        }
    }

    pub(in crate::domain::guard::scripts) fn check_download(
        &self,
        scan: &mut Scan<'_>,
        cwd: &Path,
        s: &Stage,
        context: Option<(u8, bool)>,
    ) -> Denial {
        let name = s
            .interpreter_file()
            .or_else(|| s.script().map(|(path, _)| path))?;
        let key = self.key(scan.facts, cwd, name);
        let url = self.written.get(&key)?.url.as_ref()?;
        scan.download.get_or_insert_with(|| url.clone());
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
            if s.name() == "printf" && !append {
                self.formatted.insert(key.clone());
            } else {
                self.formatted.remove(&key);
            }
            self.written.entry(key).or_default().text = Some(join(&before, &text));
        }
    }
}
