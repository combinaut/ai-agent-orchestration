mod guards;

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

fn snap_with(
    status: SourceStatus,
    coordinator: Option<AgentRow>,
    groups: Vec<AgentGroup>,
    order_degraded: bool,
) -> AgentsSnapshot {
    AgentsSnapshot {
        rev: 1,
        captured_utc: 1_767_180_000,
        status,
        coordinator,
        groups,
        others: Vec::new(),
        omitted: 0,
        order_degraded,
    }
}

#[test]
fn hostile_text_is_escaped_and_single_line_with_no_inline_styles() {
    let snap = snap_with(
        SourceStatus::Live,
        Some(row(
            "a0",
            "<script>alert(1)</script>\r\n\x1b[31m",
            Role::Coordinator,
            7,
        )),
        Vec::new(),
        false,
    );
    let frag = fragment(&snap);
    assert!(!frag.contains("<script>") && frag.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!frag.contains('\n') && !frag.contains('\r') && !frag.contains("style="));
    assert!(frag.contains("<time datetime=\""));
    let signed = Signed {
        csrf: "tok",
        left: Duration::from_secs(60),
    };
    let full = page(&signed, &snap, 0).into_string();
    assert!(!full.contains("style=") && full.contains("href=\"/app.css\""));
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
    let pair = snap_with(
        SourceStatus::Live,
        None,
        vec![AgentGroup {
            band: 3,
            architect: Some(row("a1", "Harbor", Role::Architect, 3)),
            workers: vec![row("w1", "tide", Role::Worker, 3)],
        }],
        false,
    );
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
    let frag = fragment(&snap_with(SourceStatus::Live, None, groups, false));
    assert!(frag.len() <= MAX_FRAGMENT_BYTES, "len={}", frag.len());
    assert!(frag.contains("more agents not shown"), "{frag}");
}

fn assert_down_page(down: &AgentsSnapshot) {
    assert!(
        fragment(down).contains("Cannot reach Herdr (since ")
            && !fragment(down).contains("No agents running")
    );
    let signed = Signed {
        csrf: "tok",
        left: Duration::from_secs(60),
    };
    let html = page(&signed, down, 0).into_string();
    assert!(!html.contains("No agents running") && html.contains("Herdr unavailable"));
    assert!(html.find("id=\"stream-note\"").unwrap() < html.find("id=\"agents-root\"").unwrap());
}

#[test]
fn empty_and_stale_and_unavailable_states_render_exact_messages() {
    let empty = snap_with(SourceStatus::Live, None, Vec::new(), true);
    let html = fragment(&empty);
    assert!(html.contains("No agents running"));
    assert!(html.contains("Sidebar order unavailable; showing default colours."));
    let stale = snap_with(
        SourceStatus::Stale {
            last_ok_utc: 1_767_180_000,
        },
        None,
        Vec::new(),
        false,
    );
    assert!(fragment(&stale).contains("Herdr unreachable — last updated "));
    let down = snap_with(
        SourceStatus::Unavailable {
            since_utc: 1_767_180_000,
        },
        None,
        Vec::new(),
        false,
    );
    assert_down_page(&down);
}
