use super::*;
const COLUMNS: &str = "band band_worker icon fresh_icon idle_icon stale_icon working done blocked fresh idle stale unknown";

#[test]
fn worker_labels_keep_state_marks_and_explicit_titles() {
    let terminal = "[ ! ] Action Required | Implement hello CLI | feat-hello";
    let mut data = fixture();
    let groups = Groups::resolve(&data, Groups::default());
    let options = Options::new(&groups, "Text");
    for (agent, name, title, expected) in [
        ("codex", "hello-codex", "", "hello-codex"),
        ("codex", "", "", terminal),
        ("codex", "hello-codex", "Review", "Review"),
        ("claude", "hello-claude", "", "hello-claude"),
    ] {
        let row = &mut data.agents[1];
        row["agent"] = agent.into();
        row["name"] = name.into();
        row["title"] = title.into();
        row["terminal_title"] = terminal.into();
        row["terminal_title_stripped"] = Value::Null;
        let rows = Renderer::default().paint(&data, &groups, &options, 0.);
        assert_eq!(
            rows[1].params["tokens"]["side_blocked"],
            format!("? {expected}")
        );
    }
}
fn fixture() -> Snapshot {
    serde_json::from_str(include_str!("../../../tests/fixtures/sidebar.json")).unwrap()
}
#[test]
fn tree_and_families() {
    let data = fixture();
    let g = Groups::resolve(&data, Groups::default());
    let o = Options::new(&g, "Font");
    let changes = Renderer::default().paint(&data, &g, &o, 0.);
    let screen = changes
        .iter()
        .map(|u| {
            let tokens = &u.params["tokens"];
            let row = COLUMNS
                .split_whitespace()
                .filter_map(|k| tokens[format!("side_{k}")].as_str())
                .collect::<Vec<_>>()
                .join(" ");
            format!("{} {row}", u.method)
        })
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(screen);
    let cfg = render("", &o).unwrap();
    insta::assert_snapshot!(
        "family_colours",
        cfg.lines()
            .filter(|s| s.contains("$side_icon"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(cfg, render(&cfg, &o).unwrap());
}
#[test]
fn custom_layout() {
    let user = "[ui]\r\nsidebar_width = 40\r\n[theme]\r\nname = \"custom\"\r\n";
    let g = Groups::default();
    let o = Options::new(&g, "Text");
    let cfg = render(user, &o).unwrap();
    assert!(cfg.contains("sidebar_width = 40\r\n[theme]\r\nname = \"custom\""));
    assert!(!cfg.contains("sidebar_bg"));
    assert_eq!(render(&cfg, &o).unwrap(), cfg);
    assert!(render("# >>> combinaut.agents rows", &o).is_err());
}
#[test]
fn large_frame_resumes() {
    let mut data = fixture();
    data.agents = (0..300)
        .map(|i| {
            json!({
             "terminal_id":i.to_string(), "pane_id":i.to_string(),
             "workspace_id":"a","agent_status":"working"
            })
        })
        .collect();
    let mut r = Renderer::default();
    let g = Groups::resolve(&data, Groups::default());
    let o = Options::new(&g, "Text");
    let first = r.paint(&data, &g, &o, 0.);
    assert_eq!(first.len(), 64);
    assert_eq!(r.paint(&data, &g, &o, 0.2)[0].params["pane_id"], "64");
    assert!(r.animated);
}
#[test]
fn clean_stale_tokens() {
    let row = Row {
        id: "a",
        current: &json!({"side_done":"✓","role":"architect","side_icon":"X"}),
        desired: json!({"side_icon":"X","side_blocked":"?"}),
        pane: true,
    };
    assert_eq!(
        row.patch().unwrap().params["tokens"],
        json!({"side_done":null,"side_blocked":"?"})
    );
}

#[test]
fn display_settings() {
    let mut data = fixture();
    data.tabs.push(json!({"tab_id":"tab1","label":"Review"}));
    data.agents[1]["title"] = "Worker::Search".into();
    let saved = serde_json::from_value(json!({"options":{
    "label":"Both","icons":"Off","marks":false,"bands":false,
    "headers":true,"trim":false,"theme":"Light","palette":"Slate"
    }}))
    .unwrap();
    let g = Groups::resolve(&data, saved);
    let o = Options::new(&g, "Font");
    let rows = Renderer::default().paint(&data, &g, &o, 1.);
    assert_eq!(rows[0].params["tokens"]["side_group"], "Shop");
    assert_eq!(
        rows[1].params["tokens"],
        json!({"side_blocked":"Review · Worker::Search"})
    );
    let config = render("", &o).unwrap();
    assert!(config.contains("gruvbox-light"));
    assert!(config.contains("#f9f5d7"));
}

#[test]
fn idle_tiers_have_no_mark() {
    let g = Groups::default();
    let o = Options::new(&g, "Font");
    for state in ["fresh", "idle", "stale"] {
        assert_eq!(rows::mark(state, 0., &o), "");
    }
}

#[test]
fn new_architect_label() {
    use crate::domain::agents::architect::Names;

    for area in ["Go", "go-test"] {
        let names = Names::new(
            area,
            crate::domain::agents::name_format::NameFormat::default(),
        )
        .unwrap();
        let mut data: Snapshot = serde_json::from_value(json!({
            "workspaces":[{"workspace_id":"w","label":names.area}],
            "tabs":[{"tab_id":"t","label":names.session}],
            "panes":[{"workspace_id":"w","tab_id":"t","pane_id":"p","tokens":{"role":"architect"}}]
        }))
        .unwrap();
        let groups = Groups::resolve(&data, Groups::default());
        assert!(labels::order_labels(&data, &groups).is_empty());
        data.agents.push(json!({
            "name":names.agent,"agent":"claude","workspace_id":"w","tab_id":"t","pane_id":"p"
        }));
        assert_eq!(labels::order_labels(&data, &groups)["w"], names.session);
        let mut groups = groups;
        groups.options.insert("label".into(), json!("Tab"));
        data.tabs[0]["label"] = json!("1");
        data.agents[0]["terminal_title"] = json!(names.session);
        assert_eq!(labels::order_labels(&data, &groups)["w"], names.session);
    }
}

#[test]
fn band_token_migration_clears_stale_side_band() {
    let mut data = fixture();
    data.agents[1]["tokens"] = json!({"side_band": "▎"});
    let g = Groups::resolve(&data, Groups::default());
    let o = Options::new(&g, "Text");
    let updates = Renderer::default().paint(&data, &g, &o, 0.);
    let worker_patch = updates
        .iter()
        .find(|u| u.params["pane_id"] == data.agents[1]["pane_id"])
        .unwrap();
    assert_eq!(worker_patch.params["tokens"]["side_band"], Value::Null);
    assert_eq!(worker_patch.params["tokens"]["side_band_worker"], "▎");

    data.agents[1]["tokens"] = json!({"side_band_worker": "▎"});
    data.panes.push(json!({
        "workspace_id": data.agents[1]["workspace_id"],
        "pane_id": data.agents[1]["pane_id"],
        "tokens": {"role": "architect"},
    }));
    let g = Groups::resolve(&data, Groups::default());
    let updates = Renderer::default().paint(&data, &g, &o, 0.);
    let arch_patch = updates
        .iter()
        .find(|u| u.params["pane_id"] == data.agents[1]["pane_id"])
        .unwrap();
    assert_eq!(arch_patch.params["tokens"]["side_band_worker"], Value::Null);
    assert_eq!(arch_patch.params["tokens"]["side_band"], "▆\u{200b}");
}
