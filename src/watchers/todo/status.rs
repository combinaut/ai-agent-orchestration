#[derive(Debug, PartialEq)]
pub(crate) enum Status {
    Unreadable,
    Parked,
    Active(Vec<String>),
}
pub(super) fn parse(text: &str) -> Status {
    let mut fenced = false;
    let mut section = false;
    let mut items = vec![];
    for line in text.lines() {
        if line.trim().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if line.starts_with("Paused: parked workspace=") {
            return Status::Parked;
        }
        if line.starts_with('#') {
            section = line.trim_end().eq_ignore_ascii_case("## Waits on the user");
            continue;
        }
        if section && let Some(text) = item(line) {
            items.push(text);
        }
    }
    Status::Active(items)
}
fn item(line: &str) -> Option<String> {
    let text = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = text
        .trim_matches(|c| " ()[]{}.,;:!".contains(c))
        .to_lowercase();
    (!matches!(
        trimmed.as_str(),
        "" | "none" | "none yet" | "nothing" | "nothing yet" | "n/a" | "-"
    ))
    .then_some(text)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headings_and_targets() {
        assert_eq!(
            parse(
                "## Waits on the user\n- (none)\n- send [1: yes] -> link\n```\n- ignore\n```\n## Open PRs\n- hidden"
            ),
            Status::Active(vec!["send [1: yes] -> link".into()])
        );
        assert_eq!(
            parse("Paused: parked workspace=w2\n## Waits on the user\n- item"),
            Status::Parked
        );
    }
}
