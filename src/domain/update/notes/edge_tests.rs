use super::*;

#[test]
fn paragraph_soft_break_mid_strong_keeps_leading_text() {
    let notes = parse("**First\nsecond** line");
    assert_eq!(notes.sections.len(), 1);
    assert_eq!(notes.sections[0].items.len(), 2);
    assert_eq!(notes.sections[0].items[0].text, "First");
    assert_eq!(notes.sections[0].items[1].text, "second line");
}

#[test]
fn multiline_links_preserve_word_spacing_and_paragraph_integrity() {
    let bullet = parse("* See [the\n  docs](https://example.com)");
    assert_eq!(bullet.sections[0].items[0].text, "See the docs");
    let para = parse("See [the\ndocs](https://example.com) now");
    assert_eq!(para.sections[0].items.len(), 1);
    assert_eq!(para.sections[0].items[0].text, "See the docs now");
}

#[test]
fn grouped_pr_links_and_loose_list_paragraphs_stay_clean() {
    let grouped = parse(
        "* **foo:** grouped refs ([#1](https://example.com/pull/1), [#2](https://example.com/pull/2))",
    );
    let entry = &grouped.sections[0].items[0];
    assert_eq!(entry.scope.as_deref(), Some("foo"));
    assert_eq!(entry.text, "grouped refs");
    assert_eq!(
        entry.refs,
        vec![
            Reference {
                label: "#1".into(),
                url: None,
            },
            Reference {
                label: "#2".into(),
                url: None,
            },
        ]
    );

    let loose = parse("- First.\n\n  Second.");
    assert_eq!(loose.sections[0].items[0].text, "First. Second.");
}

#[test]
fn entry_and_heading_limits_bound_the_whole_formatted_line() {
    let heading = "H".repeat(2_000);
    let scope = "s".repeat(2_000);
    let body = "b".repeat(2_000);
    let refs: String = (1..=120)
        .map(|n| format!("[#{n}](https://example.com/pull/{n})"))
        .collect::<Vec<_>>()
        .join(", ");
    let md = format!("### {heading}\n\n* **{scope}:** {body} ({refs})");
    let notes = parse(&md);
    let section = &notes.sections[0];
    assert!(section.title.as_deref().unwrap().chars().count() <= 512);
    assert!(section.items[0].format_plain().chars().count() <= 512);
}
