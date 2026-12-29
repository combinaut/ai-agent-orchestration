use super::{agents::lock, publish};
use crate::domain::agents::{close::safe, name_format::NameFormat};
use std::{
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};

const PREFIX: &str = "workspace-";
const PARKED: &str = "Paused: parked workspace=";

pub(crate) fn directory(claude: &Path, configured: &str) -> PathBuf {
    if configured.is_empty() {
        claude.join("coordinator/status")
    } else {
        configured.into()
    }
}

fn workspace_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(crate) fn stem(id: &str) -> Option<String> {
    workspace_id(id).then(|| format!("{PREFIX}{id}"))
}

pub(crate) fn filename(id: &str) -> Option<String> {
    stem(id).map(|stem| format!("{stem}.md"))
}

pub(crate) fn workspace(stem: &str) -> Option<&str> {
    stem.strip_prefix(PREFIX).filter(|id| workspace_id(id))
}

pub(crate) fn aliases(name: &str, format: &NameFormat) -> [String; 6] {
    let area = format.read(name).unwrap_or_else(|| name.into());
    let raw = NameFormat::legacy_body(name).unwrap_or(&area);
    [
        name.into(),
        NameFormat::default().show(&area),
        format!("architect-{area}"),
        format!("arch-{area}"),
        format!("architect-{raw}"),
        format!("arch-{raw}"),
    ]
}

pub(crate) fn parked_aliases(dir: &Path, id: &str) -> io::Result<Vec<String>> {
    let marker = format!("{PARKED}{id}");
    let paths = super::watch::batch(dir, "md").map_err(io::Error::other)?;
    Ok(paths
        .iter()
        .filter_map(|path| parked_alias(path, &marker))
        .collect())
}

fn parked_alias(path: &Path, marker: &str) -> Option<String> {
    let name = path.file_stem()?.to_str()?;
    if !safe(name) || workspace(name).is_some() {
        return None;
    }
    let text = publish::read(path).ok()?;
    text.lines()
        .any(|line| line.trim_end() == marker)
        .then(|| name.to_owned())
}

pub(crate) fn archive(dir: &Path, id: &str) -> io::Result<()> {
    if !dir.try_exists()? {
        return Ok(());
    }
    update(dir, id, &[], |path| {
        if !path.try_exists()? {
            return Ok(());
        }
        let date = jiff::Timestamp::now().strftime("%Y%m%dT%H%M%S%.fZ");
        let archived = path.with_extension(format!("md.{date}"));
        fs::hard_link(path, archived)?;
        fs::remove_file(path)
    })
}

pub(crate) fn update<T>(
    dir: &Path,
    id: &str,
    legacy: &[String],
    write: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    let name = filename(id).ok_or_else(|| io::Error::other("invalid architect workspace ID"))?;
    fs::create_dir_all(dir)?;
    let _guard = lock::shared(&dir.join(format!(".{name}.lock")))?;
    let path = dir.join(name);
    for alias in legacy
        .iter()
        .filter(|name| safe(name) && workspace(name).is_none())
    {
        migrate(&dir.join(format!("{alias}.md")), &path)?;
    }
    write(&path)
}

fn migrate(source: &Path, target: &Path) -> io::Result<()> {
    if !source.try_exists()? {
        return Ok(());
    }
    let original = publish::read(source)?;
    if !target.try_exists()? {
        return fs::rename(source, target);
    }
    let mut current = publish::read(target)?;
    let active = original
        .split_inclusive('\n')
        .filter(|line| !line.starts_with(PARKED))
        .collect::<String>();
    for (heading, _, body) in sections(&active) {
        add_section(&mut current, heading, body);
    }
    publish::write(target, &current)?;
    fs::remove_file(source)
}

fn sections(text: &str) -> impl Iterator<Item = (&str, usize, &str)> {
    let mut rest = text;
    let mut heading = "";
    let mut offset = 0;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let split = next_heading(rest);
        let (end, next) = split.unwrap_or((rest.len(), ""));
        let section = (heading, offset + end, &rest[..end]);
        offset += end + next.len();
        rest = &rest[end + next.len()..];
        heading = next.trim_end();
        Some(section)
    })
}

fn next_heading(text: &str) -> Option<(usize, &str)> {
    text.split_inclusive('\n')
        .scan((0, false), |(at, fenced), line| {
            let start = *at;
            *at += line.len();
            if line.trim_start().starts_with("```") {
                *fenced = !*fenced;
            }
            Some((start, line, *fenced))
        })
        .find_map(|(start, line, fenced)| {
            (!fenced && line.starts_with("## ")).then_some((start, line))
        })
}

fn add_section(text: &mut String, heading: &str, body: &str) {
    if body.trim().is_empty() && heading.is_empty() {
        return;
    }
    let existing = sections(text).find(|(name, _, _)| name.eq_ignore_ascii_case(heading));
    if let Some((_, end, old)) = existing {
        if !contains_lines(old, body) {
            text.insert_str(end, &format!("\n{body}\n"));
        }
    } else {
        let _ = write!(text, "\n\n{heading}\n{body}");
    }
}

fn contains_lines(text: &str, body: &str) -> bool {
    let lines: Vec<_> = body.lines().collect();
    lines.is_empty()
        || text
            .lines()
            .collect::<Vec<_>>()
            .windows(lines.len())
            .any(|window| window == lines)
}

#[test]
fn status_merge_preserves_line_prefixes() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("arch-lead.md");
    let target = dir.path().join("workspace-a.md");
    let parked = "Paused: parked workspace=a\n## Waits on the user\n- merge PR 34";
    fs::write(&source, parked).unwrap();
    fs::write(&target, "## Waits on the user\n- merge PR 340\n").unwrap();
    migrate(&source, &target).unwrap();
    let merged = fs::read_to_string(target).unwrap();
    assert!(!merged.contains("Paused: parked workspace="), "{merged}");
    for line in ["- merge PR 340", "- merge PR 34"] {
        assert!(merged.lines().any(|row| row == line), "{merged}");
    }
    assert!(!source.exists());
}
