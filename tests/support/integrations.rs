use super::{fs, home, install_env};

const HERDR: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/bin/plugins"
case "$*" in
  --version) echo 'herdr 0.9.5';;
  'workspace list') echo server_not_running >&2; exit 1;;
esac
exit 0
"#;
const MANAGER: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/bin/services"
case "$*" in
  print*|*is-active*|*is-enabled*) exit 1;;
esac
exit 0
"#;

#[test]
fn offline_plugins_font_keys_and_services() {
    let temp = home();
    let root = temp.path();
    fs::write(root.join("bin/herdr"), HERDR).unwrap();
    for manager in ["launchctl", "systemctl"] {
        fs::write(root.join("bin").join(manager), MANAGER).unwrap();
    }
    fs::write(
        root.join(".claude/orchestration.toml"),
        "[watchers]\nservice=true\n[herdr]\nbin='/bin/herdr'\nsocket='/a&b'\n[pr]\nauthor='me'\n",
    )
    .unwrap();
    install_env(root, false, "herdr");
    check_integrations(root);
}

fn check_integrations(root: &std::path::Path) {
    let plugins = fs::read_to_string(root.join("bin/plugins")).unwrap();
    assert_eq!(plugins.matches("plugin link ").count(), 6);
    assert!(!plugins.contains("action invoke"));
    let keys = fs::read_to_string(root.join(".config/herdr/config.toml")).unwrap();
    assert_eq!(keys.matches("[[keys.command]]").count(), 3);
    let mac = cfg!(target_os = "macos");
    let fonts = if mac {
        "Library/Fonts"
    } else {
        ".local/share/fonts"
    };
    let font = "HerdrSidebarIcons-Regular.ttf";
    assert_eq!(
        fs::read(root.join(fonts).join(font)).unwrap(),
        fs::read(std::path::Path::new("env/herdr/agents-plugin/font").join(font)).unwrap()
    );
    check_services(root, mac);
}
fn check_services(root: &std::path::Path, mac: bool) {
    let calls = fs::read_to_string(root.join("bin/services")).unwrap();
    assert!(calls.contains(if mac {
        "bootstrap gui/"
    } else {
        "enable --now"
    }));
    let dir = root.join(".claude/coordinator/watchers");
    let unit = if mac {
        "service/macos/orch.coord-watcher-context.plist"
    } else {
        "service/linux/orch.coord-watcher-context.service"
    };
    let rendered = fs::read_to_string(dir.join(unit)).unwrap();
    assert!(!rendered.contains("@ORCH_"));
    assert!(rendered.contains(if mac { "/a&amp;b" } else { "/a&b" }));
    assert!(dir.join(".registered-revision").is_file());
}
