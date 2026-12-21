#!/usr/bin/env bats
# shellcheck disable=SC2154
load test_helper

setup() {
  [ -n "${SETUP_PLAN_BIN:-}" ] || skip "set SETUP_PLAN_BIN to the built orch binary"
  setup_fixture
}

teardown() {
  if [ -n "${SETUP_PLAN_BIN:-}" ]; then
    teardown_fixture
  fi
}

snapshot() {
  python3 - <<'PY'
from pathlib import Path
for path in sorted(Path.home().rglob("*")):
    st = path.lstat()
    print(path, st.st_ino, st.st_size, st.st_mtime_ns, st.st_mode)
PY
}

preview() {
  snapshot >"$TMP/before"
  run "$SETUP_PLAN_BIN" setup plan --source "$SRC" "$@"
  snapshot >"$TMP/after"
  diff -u "$TMP/before" "$TMP/after"
}

@test "setup plan matches the installer in a temporary home" {
  preview --links-only
  [ "$status" -eq 1 ]
  install_fails_first=0
  /bin/bash "$SRC/install.sh" --links-only || install_fails_first=$?
  [ "$install_fails_first" -eq 1 ]
  preview
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" >"$TMP/plan"
  fresh_install
  python3 - "$TMP/plan" "$CLONE" <<'PY'
import json
import sys
from pathlib import Path

home = Path.home()
clone = Path(sys.argv[2])
links = {}
files = set()
settings = json.loads((home / ".claude/settings.json").read_text())
for row in Path(sys.argv[1]).read_text().splitlines():
    op, name, *args = row.split("\t")
    path = Path(name)
    if op == "link":
        links[path] = Path(args[0])
    elif op == "mkdir":
        assert path.is_dir() and not path.is_symlink(), path
    elif op == "clone":
        assert path == clone.resolve()
    elif op == "write":
        files.add(path)
    elif op == "merge":
        files.add(path)
        event, value = args[0].split(" ", 1)
        if event == "permissions.allow":
            assert value in settings["permissions"]["allow"]
        elif event == "statusLine":
            assert value == settings["statusLine"]["command"]
        else:
            commands = [h["command"] for g in settings["hooks"][event] for h in g["hooks"]]
            assert value.removeprefix("Bash ") in commands
    else:
        raise AssertionError(row)
actual = {p for p in home.rglob("*") if not p.is_dir() or p.is_symlink()
          if clone not in p.parents}
actual_links = {p: p.readlink() for p in actual if p.is_symlink()}
assert links == actual_links, (links.items() ^ actual_links.items())
assert files == actual - actual_links.keys(), files ^ (actual - actual_links.keys())
assert set(map(Path, (home / ".claude/.orch-links").read_text().splitlines())) == set(links)
PY
  preview
  [ "$status" -eq 0 ]
  [ -z "$output" ] || { echo "$output"; false; }
  install_ok
  preview
  [ "$status" -eq 0 ]
  [ -z "$output" ] || { echo "$output"; false; }
  local dir="$HOME/.claude"
  mv "$dir/orchestration.toml" "$TMP/original"
  printf '%s\n' 'ORCH_PR_AUTHOR="me"' 'ORCH_HEAVY_SLOTS_MAX="6"' 'ORCH_BIG_REPO_REMOTES="acme/webapp"' >"$dir/orchestration.env"
  printf '%s\n' '{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"mine"}]}]},"statusLine":{"command":"custom"},"permissions":{"allow":["personal"]},"theme":"dark"}' >"$dir/settings.json"
  preview
  [ "$status" -eq 0 ]
  contains "$output" $'move\t'"$dir/orchestration.env"$'\t'"$dir/orchestration.env.bak"
  contains "$output" $'write\t'"$dir/orchestration.toml"
  contains "$output" $'write\t'"$dir/orchestration-repo-snippets/acme/webapp.toml"
  contains "$output" $'backup\t'"$dir/settings.json"
  contains "$output" $'merge\t'"$dir/settings.json"$'\tSessionStart '
  not_contains "$output" "statusLine"
  install_ok
  [ -f "$dir/orchestration.env.bak" ]
  [ "$(config_get ORCH_PR_AUTHOR)" = me ]
  [ "$(config_get ORCH_HEAVY_SLOTS_MAX)" = 6 ]
  grep -qx 'big_repo = true' "$dir/orchestration-repo-snippets/acme/webapp.toml"
  jq -e '.theme=="dark" and .statusLine.command=="custom" and .permissions.allow[0]=="personal" and .hooks.SessionStart[0].hooks[0].command=="mine"' "$dir/settings.json"
  preview
  [ "$status" -eq 0 ]
  [ -z "$output" ] || { echo "$output"; false; }
  use_service_state
  prepare_custom_service_config "$dir/orchestration.toml"
  HERDR_VERSION=0.9.5 preview --env herdr
  contains "$output" "agents-plugin"
  contains "$output" "HerdrSidebarIcons-Regular.ttf"
  [ "$status" -eq 0 ]
  contains "$output" $'register\t'"$dir/coordinator/watchers/service/"
  printf '%s\n' "$output" >"$TMP/services"
  HERDR_VERSION=0.9.5 install_ok --env herdr
  [ -f "$HERDR_AGENTS_PLUGIN" ]
  while IFS=$'\t' read -r action path; do
    case "$action" in
      write | register) [ -f "$path" ] ;;
      link-plugin) grep -Fx "herdr plugin link $path" "$HERDR_CALLS" ;;
    esac
  done <"$TMP/services"
  HERDR_VERSION=0.9.5 preview --env herdr
  [ "$status" -eq 0 ]
  [ -z "$output" ] || { echo "$output"; false; }
  mkdir -p "$SRC/rules"
  printf 'new rule\n' >"$SRC/rules/upstream.md"
  git -C "$SRC" add rules/upstream.md
  git -C "$SRC" rm -q coordinator/watchers/coord-cycle.sh
  git -C "$SRC" -c user.email=test@example.invalid -c user.name=test commit -qm fixture
  git -C "$ORIGIN" fetch -q "$SRC" main:main
  git -C "$CLONE" fetch -q origin
  preview --links-only
  [ "$status" -eq 0 ]
  contains "$output" $'update\t'
  contains "$output" $'link\t'"$dir/rules/upstream.md"
  contains "$output" $'remove\t'"$dir/coordinator/watchers/coord-cycle.sh"
  not_contains "$output" $'register\t'
  install_ok --links-only
  [ -L "$dir/rules/upstream.md" ]
  [ ! -L "$dir/coordinator/watchers/coord-cycle.sh" ]
  preview --links-only
  [ "$status" -eq 0 ]
  [ -z "$output" ] || { echo "$output"; false; }
  printf dirty >>"$CLONE/README.md"
  preview
  [ "$status" -eq 1 ]
  contains "$output" "local changes"
  install_fails
  contains "$output" "local changes"
}

@test "setup plan retires the same managed Radar as the installer" {
  fresh_install
  local runtime="$HOME/.claude/herdr-radar-runtime"
  mkdir -p "$runtime"
  printf '%s' "$(cd "$runtime" && pwd -P)" >"$HERDR_PLUGIN"

  HERDR_OFFLINE=1 HERDR_VERSION=0.9.5 preview --env herdr
  [ "$status" -eq 0 ]
  not_contains "$output" 'unlink-plugin-after-sidebar-start'

  HERDR_OFFLINE='' HERDR_VERSION=0.9.5 preview --env herdr
  [ "$status" -eq 0 ]
  contains "$output" $'unlink-plugin-after-sidebar-start\thhdebb.herdr-radar'
  HERDR_OFFLINE='' HERDR_VERSION=0.9.5 install_ok --env herdr
  if [ -e "$HERDR_PLUGIN" ]; then
    printf '%s\n' "$output"
    cat "$HERDR_CALLS"
    return 1
  fi
  grep -Fx 'herdr plugin unlink hhdebb.herdr-radar' "$HERDR_CALLS"
}

@test "setup plan reports the retired setting rewrite without a backup" {
  fresh_install
  local config="$HOME/.claude/orchestration.toml"
  printf '# personal\n[statusline]\nblocks = []\n[audit]\ngit_watch_repos = []\n' >"$config"

  preview
  [ "$status" -eq 0 ]
  contains "$output" $'write\t'"$config"
  not_contains "$output" $'backup\t'"$config"
  install_ok
  grep -Fx '# personal' "$config"
  run grep -F 'git_watch_repos' "$config"
  [ "$status" -eq 1 ]
  local backups="$HOME/.claude/backups"
  if [ -e "$backups" ]; then
    run find "$backups" -name orchestration.toml -print
    [ "$status" -eq 0 ]
    [ -z "$output" ]
  fi
}

@test "setup plan and installer ignore broken saved open work" {
  fresh_install
  use_service_state
  prepare_custom_service_config "$HOME/.claude/orchestration.toml"
  local saved="$HOME/.claude/coordinator/open-work.json" expected text

  rm -f "$saved"
  HERDR_OFFLINE=1 preview --env herdr
  [ "$status" -eq 0 ]
  expected="$output"
  for text in '{' '{}'; do
    printf '%s\n' "$text" >"$saved"
    HERDR_OFFLINE=1 preview --env herdr
    [ "$status" -eq 0 ]
    [ "$output" = "$expected" ]
  done
  for text in '{' '{}'; do
    printf '%s\n' "$text" >"$saved"
    HERDR_OFFLINE=1 install_ok --env herdr
    contains "$output" 'daily legacy map job (set ORCH_LEGACY_MAP_REPO'
    not_contains "$output" 'open-work.json'
  done
}
