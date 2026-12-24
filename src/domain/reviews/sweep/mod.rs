mod changes;
pub(crate) use changes::Change;
use regex::Regex;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
const LIMIT: u64 = 400;
type Unit = Vec<Change>;
fn total(unit: &[Change]) -> u64 {
    unit.iter().filter_map(|c| c.lines).sum()
}
fn directories(path: &str) -> impl Iterator<Item = &str> {
    path.rsplit_once('/')
        .map_or("", |p| p.0)
        .split('/')
        .filter(|p| !p.is_empty())
}
fn test_dir(s: &str) -> bool {
    matches!(s, "test" | "tests" | "spec" | "__tests__")
}
struct Source<'a> {
    path: &'a str,
    stem: String,
    dirs: HashSet<&'a str>,
    test: bool,
    live: bool,
}
impl<'a> Source<'a> {
    fn new(change: &'a Change, tests: &Regex, extension: &Regex) -> Self {
        let path = change.path.as_str();
        let name = path.rsplit('/').next().unwrap_or_default();
        let stem = extension
            .replace(name.strip_prefix("test_").unwrap_or(name), "")
            .to_lowercase()
            .replace('-', "_");
        Self {
            path,
            stem,
            dirs: directories(path).filter(|s| !test_dir(s)).collect(),
            test: directories(path).any(test_dir) || tests.is_match(name),
            live: change.status != 'D',
        }
    }
    fn anchor(&self, others: Option<&Vec<&Self>>) -> &'a str {
        if self.live && !self.test {
            return self.path;
        }
        others
            .into_iter()
            .flatten()
            .filter(|s| s.path != self.path && (s.live || self.test))
            .min_by_key(|s| {
                (
                    !s.live,
                    Reverse(self.dirs.intersection(&s.dirs).count()),
                    s.path,
                )
            })
            .map_or(self.path, |s| s.path)
    }
}
fn anchors(files: &[Change]) -> Result<Vec<String>, regex::Error> {
    let tests = Regex::new(r"^test_|_(spec|test)\.[^.]+$|\.(test|spec)\.[^.]+$|\.bats$")?;
    let extension = Regex::new(r"(_spec|_test|\.test|\.spec)?\.[^.]+$")?;
    let sources = files
        .iter()
        .map(|f| Source::new(f, &tests, &extension))
        .collect::<Vec<_>>();
    let mut by_stem = BTreeMap::new();
    for src in sources.iter().filter(|s| !s.test) {
        by_stem.entry(&src.stem).or_insert_with(Vec::new).push(src);
    }
    Ok(sources
        .iter()
        .map(|s| s.anchor(by_stem.get(&s.stem)).to_owned())
        .collect())
}
#[derive(Serialize)]
pub(crate) struct Slice {
    pub name: String,
    pub lines: u64,
    pub files: Unit,
}
fn pack(name: &str, mut group: Vec<Unit>) -> Vec<Slice> {
    group.sort_by_cached_key(|u| (Reverse(total(u)), u[0].path.clone()));
    let mut bins: Vec<Slice> = vec![];
    for unit in group {
        let size = total(&unit);
        if let Some(bin) = bins.iter_mut().find(|b| b.lines + size <= LIMIT) {
            bin.files.extend(unit);
            bin.lines += size;
        } else {
            bins.push(Slice {
                name: name.into(),
                lines: size,
                files: unit,
            });
        }
    }
    let many = bins.len() > 1;
    for (i, bin) in bins.iter_mut().enumerate() {
        bin.files.sort_by(|a, b| a.path.cmp(&b.path));
        if many {
            bin.name = format!("{name}#{}", i + 1);
        } else if name == "binary" {
            bin.name.push_str(" (text)");
        }
    }
    bins
}
pub(crate) fn plan(files: Unit) -> Result<Vec<Slice>, regex::Error> {
    let (text, binary): (Unit, Unit) = files.into_iter().partition(|f| f.lines.is_some());
    let mut units = BTreeMap::<String, Unit>::new();
    for (key, file) in anchors(&text)?.into_iter().zip(text) {
        units.entry(key).or_default().push(file);
    }
    let mut groups = BTreeMap::<String, Vec<Unit>>::new();
    for (key, unit) in units {
        let feature = directories(&key).take(2).collect::<Vec<_>>().join("/");
        let group = groups
            .entry(if feature.is_empty() {
                ".".into()
            } else {
                feature
            })
            .or_default();
        if total(&unit) > LIMIT {
            group.extend(unit.into_iter().map(|file| vec![file]));
        } else {
            group.push(unit);
        }
    }
    let mut slices = groups
        .into_iter()
        .flat_map(|(k, g)| pack(&k, g))
        .collect::<Vec<_>>();
    if !binary.is_empty() {
        slices.push(Slice {
            name: "binary".into(),
            lines: 0,
            files: binary,
        });
    }
    Ok(slices)
}
mod brief;
pub(crate) mod comment;
pub(crate) mod discussion;
mod history;
pub(crate) mod jobs;
pub(crate) mod report;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod discussion_tests;

#[cfg(test)]
mod comment_tests;
#[cfg(test)]
mod parity;
