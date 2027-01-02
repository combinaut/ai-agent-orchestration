use super::follow::{Row, printable, visible_heading};
use crate::domain::agents::{architect::Names, name_format::NameFormat, start::valid_name};

pub(crate) fn label(text: &str) -> String {
    if let Some(q) = super::question::parse(text) {
        return printable(&format!("{} {} (pick {})", q.title, q.why, q.pick));
    }
    let text = printable(text);
    let Some((body, target)) = text.rsplit_once("->") else {
        return text;
    };
    let target = target.trim();
    let tag = if target.starts_with("http") {
        "PR on GitHub"
    } else {
        target.split_once("::").map_or(target, |(_, v)| v)
    };
    format!("{}  [{tag}]", body.trim_end())
}

pub(crate) fn owner(row: &Row, format: &NameFormat) -> String {
    printable(raw_owner(row, format))
}

pub(crate) fn raw_owner<'a>(row: &'a Row, format: &NameFormat) -> &'a str {
    let heading = visible_heading(&row.heading, &row.source);
    let wait = row.wait();
    if !heading.is_empty()
        && heading != row.source
        && heading.strip_suffix(".md") != Some(wait.owner)
    {
        return heading;
    }
    wait.target()
        .filter(|name| agent_name(name, format))
        .unwrap_or(wait.owner)
}

pub(crate) fn strip_target(text: &str) -> &str {
    text.rsplit_once(" -> ")
        .map_or(text, |(body, _)| body.trim_end())
}

#[cfg(any(feature = "remote", test))]
pub(crate) fn age_tag(display: &str) -> Option<&str> {
    let rest = display.strip_prefix('[')?;
    let (tag, _) = rest.split_once("] ")?;
    (!tag.is_empty()).then_some(tag)
}

fn agent_name(name: &str, format: &NameFormat) -> bool {
    name == "Coordinator"
        || valid_name(name)
        || format
            .identify(name)
            .is_some_and(|area| Names::new(&area, format.clone()).is_ok())
}

#[cfg(test)]
pub(crate) fn test_row(source: &str, heading: &str, text: &str, display: &str) -> Row {
    Row {
        source: source.into(),
        heading: heading.into(),
        text: text.into(),
        display: display.into(),
        id: format!("{source}\0{text}"),
        generation: None,
        paused: false,
    }
}

#[cfg(test)]
mod tests {
    use super::test_row as row;
    use super::*;

    #[test]
    fn label_formats_github_and_agent_targets() {
        assert_eq!(
            label("Merge PR 12 -> https://github.com/example/shop/pull/12"),
            "Merge PR 12  [PR on GitHub]"
        );
        assert_eq!(label("Ship? -> Architect::Harbor"), "Ship?  [Harbor]");
        assert_eq!(label("Plain wait"), "Plain wait");
    }

    #[test]
    fn owner_resolves_heading_agent_target_or_stem() {
        let fmt = NameFormat::default();
        let plain = row("harbor.md", "harbor.md", "Merge? -> acme/repo#4", "");
        assert_eq!(owner(&plain, &fmt), "harbor");
        let targeted = row(
            "workspace-w1.md",
            "workspace-w1.md",
            "Ship? -> Architect::Harbor",
            "",
        );
        assert_eq!(owner(&targeted, &fmt), "Architect::Harbor");
        let headed = row(
            "workspace-w1.md",
            "Harbor <!-- workspace-w1.md -->",
            "Ship? -> https://github.com/example/shop/pull/9",
            "",
        );
        assert_eq!(owner(&headed, &fmt), "Harbor");
    }

    #[test]
    fn strip_target_and_age_tag_extract_parts() {
        assert_eq!(
            strip_target("Pick option -> https://github.com/example/shop/pull/9"),
            "Pick option"
        );
        assert_eq!(strip_target("No target"), "No target");
        assert_eq!(age_tag("[14m] Pick option"), Some("14m"));
        assert_eq!(age_tag("[now] Pick option"), Some("now"));
        assert_eq!(age_tag("No tag"), None);
    }
}
