use super::follow::PANE;
use std::collections::BTreeSet;

pub(crate) fn same_question(question: &str, item: &str) -> bool {
    fn body(text: &str) -> &str {
        text.rsplit_once(" -> ").map_or(text, |(body, _)| body)
    }
    body(question) == body(item)
}

pub(crate) fn answered<'a>(
    previous: impl Iterator<Item = &'a String>,
    current: impl Iterator<Item = &'a String>,
) -> Vec<String> {
    let questions = previous
        .filter_map(|id| {
            let (source, text) = id.split_once('\0')?;
            Some((source, text.strip_prefix(PANE)?))
        })
        .collect::<Vec<_>>();
    if questions.is_empty() {
        return Vec::new();
    }
    current
        .filter(|id| {
            let Some((source, text)) = id.split_once('\0') else {
                return false;
            };
            questions
                .iter()
                .any(|(owner, q)| source == *owner && same_question(q, text))
        })
        .cloned()
        .collect()
}

pub(super) fn blocked_sources<'a>(ids: impl Iterator<Item = &'a String>) -> BTreeSet<&'a str> {
    ids.filter_map(|id| id.split_once('\0'))
        .filter_map(|(source, text)| text.starts_with(PANE).then_some(source))
        .collect()
}

pub(crate) fn labeled_heading(name: &str, source: &str) -> String {
    format!("{name} <!-- {source} -->")
}

pub(crate) fn visible_heading<'a>(heading: &'a str, source: &str) -> &'a str {
    heading
        .rsplit_once(" <!-- ")
        .filter(|(_, marker)| marker.strip_suffix(" -->") == Some(source))
        .map_or(heading, |(name, _)| name)
}
