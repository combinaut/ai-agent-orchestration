use super::*;

const V140_BODY: &str = "\
## [1.4.0](https://github.com/combinaut/ai-agent-orchestration/compare/v1.3.1...v1.4.0) (2026-12-28)


### Features

* **doctor:** run every available fix from Settings &gt; Doctor ([#352](https://github.com/combinaut/ai-agent-orchestration/issues/352)) ([4d542b0](https://github.com/combinaut/ai-agent-orchestration/commit/4d542b09810ebaff8bc48a2e782c65f219f577f7))
* **site:** add the project page and docs at orch.combinaut.com ([#345](https://github.com/combinaut/ai-agent-orchestration/issues/345)) ([60a708e](https://github.com/combinaut/ai-agent-orchestration/commit/60a708ef055e476828e222bff101dd278bb05f79))


### Bug Fixes

* **pr-tabs:** open the repo list at once and highlight the best match ([#351](https://github.com/combinaut/ai-agent-orchestration/issues/351)) ([a175d92](https://github.com/combinaut/ai-agent-orchestration/commit/a175d925d652d9490f307581bcab1f992d90c0ee))
* **setup:** skip named pipes and sockets in moved folders ([#349](https://github.com/combinaut/ai-agent-orchestration/issues/349)) ([66cd911](https://github.com/combinaut/ai-agent-orchestration/commit/66cd911f7bcf7535c978d723afaff697695de246))";

fn issue_ref(label: &str) -> Reference {
    let number = label.trim_start_matches('#');
    Reference {
        label: label.to_owned(),
        url: Some(format!(
            "https://github.com/combinaut/ai-agent-orchestration/issues/{number}"
        )),
    }
}

fn plain_ref(label: &str) -> Reference {
    Reference {
        label: label.to_owned(),
        url: None,
    }
}

fn item(scope: Option<&str>, text: &str, refs: Vec<Reference>) -> Entry {
    Entry {
        scope: scope.map(str::to_owned),
        text: text.to_owned(),
        refs,
        detail: None,
    }
}

fn section(title: Option<&str>, items: Vec<Entry>) -> Section {
    Section {
        title: title.map(str::to_owned),
        subtitle: None,
        items,
    }
}

#[test]
fn real_v140_release_parses_sections_scopes_entities_and_pr_numbers() {
    let notes = parse(V140_BODY);
    let new = vec![
        item(
            Some("doctor"),
            "run every available fix from Settings > Doctor",
            vec![issue_ref("#352")],
        ),
        item(
            Some("site"),
            "add the project page and docs at orch.combinaut.com",
            vec![issue_ref("#345")],
        ),
    ];
    let fixed = vec![
        item(
            Some("pr-tabs"),
            "open the repo list at once and highlight the best match",
            vec![issue_ref("#351")],
        ),
        item(
            Some("setup"),
            "skip named pipes and sockets in moved folders",
            vec![issue_ref("#349")],
        ),
    ];
    assert_eq!(notes.count(), 4);
    assert_eq!(
        notes.sections,
        vec![section(Some("New"), new), section(Some("Fixed"), fixed)]
    );
}

#[test]
fn real_v140_release_formats_clean_plain_cli_output() {
    let plain = parse(V140_BODY).format_plain("Update available  1.3.1 → 1.4.0", None);
    assert_eq!(
        plain,
        "\
Update available  1.3.1 → 1.4.0

New
• doctor: run every available fix from Settings > Doctor #352
• site: add the project page and docs at orch.combinaut.com #345

Fixed
• pr-tabs: open the repo list at once and highlight the best match #351
• setup: skip named pipes and sockets in moved folders #349"
    );
}

#[test]
fn custom_sections_keep_titles_and_unscoped_items_work() {
    let body = "\
### Bug Fixes

* include SQLite in the orch binary ([#347](https://github.com/combinaut/ai-agent-orchestration/issues/347)) ([61cf397](https://github.com/combinaut/ai-agent-orchestration/commit/61cf397414976a8a6f106c610a464acbd55f082f))

### Performance Improvements

* **cache:** cut lookup time in half ([abc1234](https://github.com/combinaut/ai-agent-orchestration/commit/abc1234))";
    let notes = parse(body);
    assert_eq!(
        notes.sections,
        vec![
            section(
                Some("Fixed"),
                vec![item(
                    None,
                    "include SQLite in the orch binary",
                    vec![issue_ref("#347")],
                )]
            ),
            section(
                Some("Performance Improvements"),
                vec![item(Some("cache"), "cut lookup time in half", vec![])]
            ),
        ]
    );
}

#[test]
fn plain_lines_and_empty_bodies_never_fail() {
    let plain = parse("First plain line &amp; more\nSecond line with https://example.com/x");
    assert_eq!(
        plain.sections,
        vec![section(
            None,
            vec![
                item(None, "First plain line & more", vec![]),
                item(None, "Second line with", vec![]),
            ],
        )]
    );
    assert_eq!(parse("").sections, Vec::<Section>::new());
    assert_eq!(parse("   \n\t\n").sections, Vec::<Section>::new());
}

#[test]
fn plain_refs_github_urls_and_changelog_noise_are_cleaned() {
    let body = "- one (#12)\n* two in https://github.com/o/r/pull/34\n\n**Full Changelog**: https://github.com/o/r/compare/v1...v2";
    let bullets = parse(body);
    assert_eq!(
        bullets.sections,
        vec![section(
            None,
            vec![
                item(None, "one", vec![plain_ref("#12")]),
                item(None, "two", vec![plain_ref("#34")]),
            ],
        )]
    );
}

#[test]
fn advice_sections_match_release_entry_structure() {
    let tools = Section::advice(
        "Tool updates",
        Some("(included in Update now)"),
        &["- Herdr: 0.9.4 → 0.9.5\n    $ brew upgrade herdr".into()],
    )
    .unwrap();
    assert_eq!(
        tools.heading_plain().as_deref(),
        Some("Tool updates (included in Update now)")
    );
    assert_eq!(
        tools.items[0],
        Entry {
            scope: Some("Herdr".into()),
            text: "0.9.4 → 0.9.5".into(),
            refs: Vec::new(),
            detail: Some("$ brew upgrade herdr".into()),
        }
    );
    let models = Section::advice(
        "Newer models",
        None,
        &[
            "- models.claude: opus-4-5 → opus-4-6".into(),
            "Update models in Settings > Models.".into(),
        ],
    )
    .unwrap();
    assert_eq!(models.items.len(), 2);
    assert_eq!(models.items[0].scope.as_deref(), Some("models.claude"));
    assert_eq!(models.items[1].scope, None);
}
