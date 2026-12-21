use super::super::{Layout, Settings};
use super::{Error, PathBuf, read, variable};

const KEYS: [(&str, &str, &str, &str); 3] = [
    ("todo", "to-do", "prefix+t", "to-do list"),
    (
        "settings",
        "settings",
        "prefix+shift+s",
        "orchestration settings",
    ),
    ("usage", "AI usage", "prefix+shift+u", "AI usage"),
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
            let prefix = &text[..left.start];
            let blank = prefix == nl || prefix.ends_with(&format!("{nl}{nl}"));
            text.replace_range(left.start - usize::from(blank) * nl.len()..right.end, "");
        }
        _ => return Err(Error::Refused(format!("unpaired {start} key markers"))),
    }

    Ok(())
}

pub(in crate::external::setup) fn changes(
    layout: &Layout,
    settings: &Settings,
) -> Result<Option<(PathBuf, String)>, Error> {
    let mut path = variable("XDG_CONFIG_HOME")
        .map_or_else(|| layout.home.join(".config"), PathBuf::from)
        .join("herdr/config.toml");
    if path.is_symlink() {
        path = path.canonicalize()?;
    }
    let original = if path.try_exists()? {
        read(&path)?
    } else {
        String::new()
    };
    let mut text = original.clone();
    for spec in KEYS {
        patch(&mut text, spec, !settings.disabled.contains(spec.0))?;
    }
    Ok((text != original).then_some((path, text)))
}
