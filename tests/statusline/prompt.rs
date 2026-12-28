use super::{Command, Stdio, Write, fs};
use serde_json::{Value, json};
use std::{
    io::Read,
    path::Path,
    time::{Duration, SystemTime},
};
fn render(d: &Path, data: &Value, vars: &[(&str, &str)]) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("statusline")
        .env_clear()
        .env("HOME", d)
        .env("ORCH_HERDR_USAGE_AUTO_REFRESH", "0")
        .envs(vars.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{data}").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}
fn prompt() -> Value {
    json!({"session_id":"s","model":{"display_name":"Claude"},"output_style":{"name":"brief"},"context_window":{"remaining_percentage":41}})
}
#[test]
fn usage_fields() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    let file = d.join(".claude/context-usage/s.usage");
    render(d, &prompt(), &[]);
    assert!(!file.exists());
    let data = json!({"session_id":"s","model":{"id":"opus","display_name":"Claude"},"cost":{"total_cost_usd":1.25},"rate_limits":{"five_hour":{"used_percentage":12,"resets_at":123},"seven_day":{"used_percentage":42.5,"resets_at":456},"spend_limit":{"used_percentage":33}}});
    render(d, &data, &[]);
    assert_eq!(
        fs::read_to_string(file).unwrap().trim(),
        r#"{"model":"opus","cost_usd":1.25,"seven_day_pct":42.5,"seven_day_resets_at":456,"five_hour_pct":12,"five_hour_resets_at":123,"spend_limit_pct":33}"#
    );
}
#[test]
fn atomic_sensors() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    let sensors = d.join(".claude/context-usage");
    let pane = sensors.join("panes/w:p");
    let window = sensors.join("s.window");
    let vars = [("HERDR_PANE_ID", "w:p")];
    let mut data = json!({"session_id":"s","model":{"id":"opus"},"context_window":{"context_window_size":200_000}});
    render(d, &data, &vars);
    let mut old = fs::File::open(&window).unwrap();
    let mut previous = fs::File::open(&pane).unwrap();
    data["context_window"]["context_window_size"] = json!(500_000);
    render(d, &data, &vars);
    let mut text = String::new();
    old.read_to_string(&mut text).unwrap();
    assert_eq!(text, "200000\n");
    assert_eq!(fs::read_to_string(&window).unwrap(), "500000\n");
    render(d, &prompt(), &vars);
    assert!(!window.exists() && !sensors.join("s.model").exists());
    render(d, &json!({"session_id":"new"}), &vars);
    text.clear();
    previous.read_to_string(&mut text).unwrap();
    assert_eq!(text, "s\n");
    assert_eq!(fs::read_to_string(pane).unwrap(), "new\n");
    assert_eq!(fs::read_dir(sensors.join("panes")).unwrap().count(), 1);
}
#[test]
fn unsafe_names() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    render(d, &prompt(), &[]);
    for bad in ["", ".", "..", "../outside", "a/b", "a b"] {
        render(d, &prompt(), &[("HERDR_PANE_ID", bad)]);
        render(d, &json!({"session_id":bad}), &[("HERDR_PANE_ID", "w:p")]);
    }
    assert!(!d.join(".claude/context-usage/panes").exists());
}
#[test]
fn summary() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    let vars = [("ORCH_STATUSLINE_BLOCKS", "usage")];
    assert_eq!(render(d, &prompt(), &vars), "\n");
    let dir = d.join(".claude/coordinator");
    fs::create_dir_all(&dir).unwrap();
    let now = SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs_f64();
    let weekly = |used: i32| json!([{"label":"Weekly","used":used,"reset":now+302_400.0,"duration":604_800,"observed":now}]);
    let data = json!({"gemini_probed_at":now,"limits":{"claude":weekly(96),"codex":weekly(58),"gemini":weekly(24)}});
    fs::write(dir.join("usage-cache.json"), data.to_string()).unwrap();
    assert_eq!(
        render(d, &prompt(), &[vars[0], ("NO_COLOR", "1")]),
        "C 96%↑ · X 58%↑\n"
    );
    fs::write(
        d.join(".claude/orchestration.toml"),
        "models.gemini_worker='gemini-test'",
    )
    .unwrap();
    let colored = render(d, &prompt(), &vars);
    assert!(colored.contains("\x1b[38;2;202;67;63m96%"), "{colored:?}");
    assert!(colored.contains("\x1b[38;2;56;128;74m24%"));
    let plain = [vars[0], ("NO_COLOR", "1")];
    assert_eq!(render(d, &prompt(), &plain), "C 96%↑ · X 58%↑ · G 24%\n");
    let fonts = d.join(if cfg!(target_os = "macos") {
        "Library/Fonts"
    } else {
        ".local/share/fonts"
    });
    fs::create_dir_all(&fonts).unwrap();
    fs::write(fonts.join("HerdrSidebarIcons-Regular.ttf"), "").unwrap();
    assert!(render(d, &prompt(), &plain).starts_with('\u{102000}'));
}
mod blocks;
