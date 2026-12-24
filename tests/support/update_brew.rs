use super::{BREW, Kit, NEW, script};
use std::{fs, path::Path, process::Command};

const BREW_SCRIPT: &str = r#"
[ "$HOMEBREW_NO_AUTO_UPDATE" = 1 ] || exit 1
echo "$*" >> "$HOME/calls"
case "$1" in
  info)
    IFS= read -r version < "$HOME/tap/formula"
    printf '{"formulae":[{"tap":"fixture/tools","versions":{"stable":"%s"}}]}' "$version";;
  --repo)
    [ "$2" = "fixture/tools" ] || exit 1
    printf '%s\n' "$HOME/tap";;
  upgrade)
    IFS= read -r version < "$HOME/tap/formula"
    [ "$version" = "$(/bin/cat "$HOME/expected-version")" ] || exit 1
    /bin/ln -s "$HOME/download" "$HOME/brew/bin/orch";;
  *) exit 1;;
esac"#;

fn git(kit: &Kit, dir: &Path, args: &[&str]) {
    let output = Command::new("/usr/bin/git")
        .env_clear()
        .env("HOME", kit.dir.path())
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

fn publish(kit: &Kit, version: &str) {
    fs::write(kit.file("remote/formula"), format!("{version}\n")).unwrap();
    let remote = kit.file("remote");
    git(kit, &remote, &["add", "formula"]);
    git(
        kit,
        &remote,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.com",
            "commit",
            "-m",
            "Set formula version",
        ],
    );
    fs::write(kit.file("expected-version"), format!("{version}\n")).unwrap();
    script(&kit.file("download"), &NEW.replace("99.0.0", version));
}

pub(super) fn brew_kit(version: &str) -> Kit {
    let kit = Kit::new(BREW);
    fs::create_dir(kit.file("brew/bin")).unwrap();
    script(&kit.file("brew/bin/brew"), BREW_SCRIPT);
    script(
        &kit.file("git"),
        r#"echo "git $*" >> "$HOME/calls"
export PATH=/usr/bin:/bin GIT_CONFIG_NOSYSTEM=1
exec /usr/bin/git "$@""#,
    );
    fs::create_dir(kit.file("remote")).unwrap();
    git(&kit, &kit.file("remote"), &["init", "-b", "fixture"]);
    publish(&kit, version);
    git(&kit, kit.dir.path(), &["clone", "remote", "tap"]);
    kit
}

#[test]
fn brew_follows_new_link_off_path() {
    let kit = brew_kit("99.0.0");
    kit.run("apply", true);
    assert!(kit.calls().ends_with("upgrade orch\nrefreshed\n"));
    assert!(!kit.calls().contains("sha256"));
}

#[test]
fn brew_offer_and_apply_follow_the_tap() {
    let kit = brew_kit("98.0.0");
    let check = kit.run("check", true);
    let text = String::from_utf8_lossy(&check.stdout);
    assert!(text.contains("→ v98.0.0"), "{text}");
    assert!(text.contains("Homebrew has v98.0.0, release v99.0.0 is not in the tap yet"));
    assert!(!text.contains("change one"));
    let apply = kit.run("apply", true);
    assert!(String::from_utf8_lossy(&apply.stdout).contains("Updated to v98.0.0"));
}

#[test]
fn brew_current_tap_reports_release_lag_without_upgrading() {
    let version = env!("CARGO_PKG_VERSION");
    let kit = brew_kit(version);
    let apply = kit.run("apply", true);
    let text = String::from_utf8_lossy(&apply.stdout);
    assert!(text.contains(&format!(
        "Homebrew has v{version}, release v99.0.0 is not in the tap yet"
    )));
    assert!(!kit.calls().contains("upgrade orch"));
}

#[test]
fn stale_tap_is_refreshed_once_before_offer_and_upgrade() {
    let kit = brew_kit(env!("CARGO_PKG_VERSION"));
    publish(&kit, "99.0.0");
    let hook = kit.run("hook", true);
    assert!(String::from_utf8_lossy(&hook.stdout).contains("v99.0.0"));
    assert_eq!(kit.run("hook", true).stdout, hook.stdout);
    let apply = kit.run("apply", true);
    assert!(String::from_utf8_lossy(&apply.stdout).contains("Updated to v99.0.0"));
    assert_eq!(kit.calls().matches("git ").count(), 1);
}

#[test]
fn apply_refreshes_after_failed_check() {
    let kit = brew_kit(env!("CARGO_PKG_VERSION"));
    publish(&kit, "99.0.0");
    fs::rename(kit.file("remote"), kit.file("offline")).unwrap();
    kit.run("check", false);
    fs::rename(kit.file("offline"), kit.file("remote")).unwrap();
    kit.run("apply", true);
    assert_eq!(kit.calls().matches(" pull --ff-only").count(), 2);
    assert!(kit.calls().contains("upgrade orch"));
}

#[test]
fn current_release_skips_tap_network_access() {
    let kit = brew_kit(env!("CARGO_PKG_VERSION"));
    script(
        &kit.file("curl"),
        &super::CURL.replace("99.0.0", env!("CARGO_PKG_VERSION")),
    );
    kit.run("check", true);
    assert!(!kit.calls().contains("git "));
}
