use super::super::{Layout, Settings};
use super::{Error, PathBuf, read, variable};

const KEYS: [(&str, &str, &str, &str); 4] = [
    ("todo", "to-do", "prefix+t", "to-do list"),
    (
        "settings",
        "settings",
        "prefix+shift+s",
        "orchestration settings",
    ),
    ("usage", "AI usage", "prefix+shift+u", "AI usage"),
    ("remote", "Remote", "prefix+shift+m", "Remote"),
];

fn patch(text: &mut String, spec: (&str, &str, &str, &str), enabled: bool) -> Result<(), Error> {
    let (id, name, key, label) = spec;
    let start = format!(
        "# >>> ai-agent-orchestration {name} key (managed by install.sh; edits inside are replaced)"
    );
    let end = format!("# <<< ai-agent-orchestration {name} key");
    let block = format!(
        "{start}\n[[keys.command]]\nkey = \"{key}\"\ntype = \"plugin_action\"\ncommand = \"combinaut.{id}.open\"\ndescription = \"{label}\"\n{end}\n"
    );
    let nl = newline(text);
    if enabled
        && text.replace("\r\n", "\n").contains(&block)
        && text.matches(&start).count() == 1
        && text.matches(&end).count() == 1
    {
        return Ok(());
    }
    remove(text, &start, &end, nl)?;
    if enabled {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(nl);
        }
        text.push_str(nl);
        text.push_str(&block.replace('\n', nl));
    }
    Ok(())
}
fn newline(text: &str) -> &'static str {
    if text.starts_with("\r\n")
        || text
            .split_once('\n')
            .is_some_and(|(s, _)| s.ends_with('\r'))
    {
        "\r\n"
    } else {
        "\n"
    }
}
fn remove(text: &mut String, start: &str, end: &str, nl: &str) -> Result<(), Error> {
    let mut markers = text.split_inclusive('\n').filter_map(|line| {
        let value = line.trim_end();
        (value == start || value == end).then_some((value, text.substr_range(line)?))
    });
    match (markers.next(), markers.next(), markers.next()) {
        (None, None, None) => (),
        (Some((a, left)), Some((b, right)), None) if a == start && b == end => {
            let from = block_start(&text[..left.start], nl);
            text.replace_range(from..right.end, "");
        }
        _ => return Err(Error::Refused(format!("unpaired {start} key markers"))),
    }

    Ok(())
}

pub(in crate::external::setup) fn changes(
    layout: &Layout,
    settings: &Settings,
) -> Result<Option<(PathBuf, String)>, Error> {
    planned(path(&layout.home), settings)
}
pub(in crate::external::setup) fn path(home: &std::path::Path) -> PathBuf {
    variable("XDG_CONFIG_HOME")
        .map_or_else(|| home.join(".config"), PathBuf::from)
        .join("herdr/config.toml")
}
fn planned(mut path: PathBuf, settings: &Settings) -> Result<Option<(PathBuf, String)>, Error> {
    if path.is_symlink() {
        path = path.canonicalize()?;
    }
    let original = if path.try_exists()? {
        read(&path)?
    } else {
        String::new()
    };
    let text = updated(&original, settings, None)?;
    Ok((text != original).then_some((path, text)))
}

use super::{Facts, Path, Writer};
fn updated(original: &str, settings: &Settings, stop: Option<&Path>) -> Result<String, Error> {
    let mut text = original.to_owned();
    for spec in KEYS {
        if stop.is_some_and(|p| p.ends_with(format!("{}-plugin", spec.0))) {
            break;
        }
        let enabled = spec.0 != "remote" || cfg!(feature = "remote");
        patch(
            &mut text,
            spec,
            enabled && !settings.disabled.contains(spec.0),
        )?;
    }
    Ok(text)
}

impl Writer<'_> {
    pub(super) fn link_popup(
        &mut self,
        path: &Path,
        link: impl FnOnce(&Facts, &Path) -> Result<(), Error>,
        reload: impl FnOnce(&mut Self),
    ) -> Result<(), Error> {
        let result = link(self.facts, path);
        if result.is_err()
            && let Some((config, _)) = &self.facts.integration.keys
        {
            self.publish_keys(config, Some(path), reload)?;
        }
        result
    }

    pub(super) fn publish_keys(
        &mut self,
        path: &Path,
        stop: Option<&Path>,
        reload: impl FnOnce(&mut Self),
    ) -> Result<(), Error> {
        if self.retry_keys(path, stop, || Ok(()))? {
            reload(self);
        }
        Ok(())
    }

    fn retry_keys(
        &mut self,
        path: &Path,
        stop: Option<&Path>,
        mut before_write: impl FnMut() -> Result<(), Error>,
    ) -> Result<bool, Error> {
        for _ in 0..3 {
            let original = if path.try_exists()? {
                read(path)?
            } else {
                String::new()
            };
            let body = updated(&original, &self.facts.settings, stop)?;
            if body == original {
                return Ok(false);
            }
            before_write()?;
            if self.checked(path, body.as_bytes(), 0o600, Some(&original))? {
                return Ok(true);
            }
            self.notice = Some(format!(
                "{} changed while it was being edited",
                path.display()
            ));
        }
        Err(Error::Refused(format!("{} keeps changing", path.display())))
    }
}
#[cfg(test)]
mod tests;

pub(in crate::external::setup) fn block_start(prefix: &str, nl: &str) -> usize {
    let blank = prefix == nl || prefix.ends_with(&format!("{nl}{nl}"));
    prefix.len() - usize::from(blank) * nl.len()
}
