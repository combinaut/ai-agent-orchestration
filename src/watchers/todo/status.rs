#[derive(Debug, PartialEq)]
pub(crate) enum Status {
    Unreadable,
    Parked,
    Active(Vec<String>),
}
pub(super) fn parse(text: &str) -> Status {
    crate::domain::todo::Source::waits(text).map_or(Status::Parked, Status::Active)
}
pub(in crate::watchers) fn paused(text: &str) -> bool {
    text.split("```").step_by(2).flat_map(str::lines).any(|l| {
        l.strip_prefix("Paused:")
            .is_some_and(|s| !s.trim().is_empty())
    })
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
            Status::Active(vec!["item".into()])
        );
    }
}
