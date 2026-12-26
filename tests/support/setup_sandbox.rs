use super::{Command, Path, fs, setup_fixture};
use std::os::unix::fs::PermissionsExt;

const HERDR: &str = r#"#!/bin/sh
case "$*" in
 --version) echo "herdr 0.9.5";;
 integration\ *) exec "$ORCH_FAKE_HERDR_CLAUDE" "$@";;
 'workspace list') echo server_not_running >&2; exit 1;;
 'plugin list') cat "$HOME/plugins" 2>/dev/null || :;;
 'plugin link '*)
   name=${3##*/}
   id=combinaut.${name%-plugin}
   grep -Fv -- "- $id [" "$HOME/plugins" 2>/dev/null > "$HOME/remaining" || :
   echo "- $id [local:$3]" >> "$HOME/remaining"
   mv "$HOME/remaining" "$HOME/plugins";;
 'plugin unlink '*)
   if test -f "$HOME/offline"; then
     echo '{"error":{"code":"server_not_running"}}' >&2
     exit 1
   fi
   grep -Fv -- "- $3 [" "$HOME/plugins" > "$HOME/remaining" || :
   mv "$HOME/remaining" "$HOME/plugins"
   if ! test -s "$HOME/plugins"; then rm "$HOME/plugins"; fi;;
esac
"#;

pub(super) fn tools(root: &Path) {
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    for tool in [
        "gh",
        "launchctl",
        "systemctl",
        "herdr",
        "herdr-claude",
        "fc-cache",
    ] {
        let path = bin.join(tool);
        fs::write(
            &path,
            match tool {
                "herdr" => HERDR,
                "herdr-claude" => include_str!("../fixtures/herdr-claude.sh"),
                "fc-cache" => "#!/bin/sh\nexit 0\n",
                _ => "#!/bin/sh\nexit 1\n",
            },
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    setup_fixture::create(root);
}

pub(super) fn isolated(root: &Path, exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .env_clear()
        .current_dir(root)
        .env("HOME", root.join("home"))
        .env("ORCH_HOME", root.join("home/.orch"))
        .env("CLAUDE_CONFIG_DIR", root.join("home/.claude"))
        .env("CODEX_HOME", root.join("home/.codex"))
        .env("XDG_CONFIG_HOME", root.join("home/.config"))
        .env("HERDR_SOCKET_PATH", root.join("herdr.sock"))
        .env("TMPDIR", root)
        .env("ORCH_REPO_URL", setup_fixture::origin(root))
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("ORCH_FAKE_HERDR_CLAUDE", root.join("bin/herdr-claude"))
        .env(
            "PATH",
            format!(
                "{}/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin",
                root.display()
            ),
        );
    command
}
