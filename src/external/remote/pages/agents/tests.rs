use super::*;
use crate::{
    domain::{
        agents::{SWATCHES, family::FAMILIES},
        remote::agents::{
            AgentGroup, AgentRow, AgentState, AgentsSnapshot, AiFamily, Role, sanitize,
        },
    },
    external::remote::pages::Signed,
};
use std::time::Duration;

fn row(id: &str, name: &str, role: Role, band: u8) -> AgentRow {
    AgentRow {
        id: id.into(),
        name: sanitize(name, 64),
        role,
        owner_name: (role == Role::Worker).then(|| "Harbor".into()),
        state: AgentState::Working,
        family: AiFamily::Claude,
        model: Some(sanitize("claude-opus-4-6", 48)),
        band,
    }
}

#[test]
fn hostile_text_is_escaped_and_single_line_with_no_inline_styles() {
    let snap = AgentsSnapshot {
        rev: 1,
        captured_utc: 1_767_180_000,
        status: SourceStatus::Live,
        coordinator: Some(row(
            "a0",
            "<script>alert(1)</script>\r\n\x1b[31m",
            Role::Coordinator,
            7,
        )),
        groups: Vec::new(),
        others: Vec::new(),
        omitted: 0,
        order_degraded: false,
    };
    let frag = fragment(&snap);
    assert!(!frag.contains("<script>"), "{frag}");
    assert!(
        frag.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "{frag}"
    );
    assert!(!frag.contains('\n') && !frag.contains('\r'));
    assert!(!frag.contains("style="), "{frag}");
    assert!(frag.contains("<time datetime=\""));
    let signed = Signed {
        csrf: "tok",
        left: Duration::from_secs(60),
    };
    let full = page(&signed, &snap, 0).into_string();
    assert!(!full.contains("style="), "{full}");
    assert!(full.contains("href=\"/app.css\""));
    assert!(full.contains("aria-current=\"page\""));
}

#[test]
fn css_matches_sidebar_swatches_and_family_colours() {
    let css = include_str!("../../app.css");
    for (i, (_, hex)) in SWATCHES.iter().enumerate() {
        let rule = format!(".b{i}{{--hue:{hex}}}");
        assert!(css.contains(&rule), "missing {rule} in app.css");
    }
    for (name, hex) in FAMILIES {
        let rule = format!(".ai-{name}{{color:{hex}}}");
        assert!(css.contains(&rule), "missing {rule} in app.css");
    }
}

#[test]
fn css_preserves_contrast_wrap_and_stripe_widths() {
    let css = include_str!("../../app.css");
    assert!(css.contains("--red:") && css.contains(".tag i.d{background:var(--red)}"));
    assert!(!css.contains(".group.stale{opacity:") && !css.contains(".meta.stale{opacity:"));
    assert!(css.contains("width:7px") && css.contains(".row.sub::after{width:3px}"));
    let tag = css
        .split(".tag{")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    assert!(!tag.contains("white-space:nowrap"), "{tag}");
    let pair = AgentsSnapshot {
        rev: 1,
        captured_utc: 1_767_180_000,
        status: SourceStatus::Live,
        coordinator: None,
        groups: vec![AgentGroup {
            band: 3,
            architect: Some(row("a1", "Harbor", Role::Architect, 3)),
            workers: vec![row("w1", "tide", Role::Worker, 3)],
        }],
        others: Vec::new(),
        omitted: 0,
        order_degraded: false,
    };
    let html = fragment(&pair);
    assert!(html.contains("class=\"row b3 on\"") && html.contains("class=\"row b3 sub\""));
}

#[test]
fn fragment_caps_large_agent_lists_within_64_kib() {
    let groups: Vec<_> = (0..128)
        .map(|i| AgentGroup {
            band: u8::try_from(i % 16).unwrap(),
            architect: Some(row(
                &format!("a{i}"),
                &"LongArchitectName".repeat(4),
                Role::Architect,
                0,
            )),
            workers: vec![row(
                &format!("w{i}"),
                &"LongWorkerName".repeat(4),
                Role::Worker,
                0,
            )],
        })
        .collect();
    let snap = AgentsSnapshot {
        rev: 1,
        captured_utc: 1_767_180_000,
        status: SourceStatus::Live,
        coordinator: None,
        groups,
        others: Vec::new(),
        omitted: 0,
        order_degraded: false,
    };
    let frag = fragment(&snap);
    assert!(frag.len() <= MAX_FRAGMENT_BYTES, "len={}", frag.len());
    assert!(frag.contains("more agents not shown"), "{frag}");
}

fn assert_unavailable_page(down: &AgentsSnapshot) {
    let down_html = fragment(down);
    assert!(
        down_html.contains("Cannot reach Herdr (since ")
            && !down_html.contains("No agents running")
    );
    let signed = Signed {
        csrf: "tok",
        left: Duration::from_secs(60),
    };
    let down_page = page(&signed, down, 0).into_string();
    assert!(!down_page.contains("No agents running") && down_page.contains("Herdr unavailable"));
    assert!(
        down_page.find("id=\"stream-note\"").unwrap()
            < down_page.find("id=\"agents-root\"").unwrap()
    );
}

#[test]
fn empty_and_stale_and_unavailable_states_render_exact_messages() {
    let empty = AgentsSnapshot {
        rev: 1,
        captured_utc: 1_767_180_000,
        status: SourceStatus::Live,
        coordinator: None,
        groups: Vec::new(),
        others: Vec::new(),
        omitted: 0,
        order_degraded: true,
    };
    let html = fragment(&empty);
    assert!(html.contains("No agents running"));
    assert!(html.contains("Sidebar order unavailable; showing default colours."));
    let stale = AgentsSnapshot {
        status: SourceStatus::Stale {
            last_ok_utc: 1_767_180_000,
        },
        ..empty.clone()
    };
    assert!(fragment(&stale).contains("Herdr unreachable — last updated "));
    let down = AgentsSnapshot {
        status: SourceStatus::Unavailable {
            since_utc: 1_767_180_000,
        },
        order_degraded: false,
        ..empty
    };
    assert_unavailable_page(&down);
}
