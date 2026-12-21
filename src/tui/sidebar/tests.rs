use super::*;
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
let row="band icon fresh_icon idle_icon stale_icon working done blocked fresh idle stale unknown".split_whitespace()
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
    assert_eq!(render(&cfg, &o).unwrap(), cfg);
    assert!(render("# >>> combinaut.agents rows", &o).is_err());
}
#[test]
fn large_frame_resumes() {
    let mut data = fixture();
    data.agents=(0..300).map(|i|json!({"terminal_id":i.to_string(),"pane_id":i.to_string(),"workspace_id":"a","agent_status":"working"})).collect();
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
