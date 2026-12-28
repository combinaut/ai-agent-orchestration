#!/bin/bash
# Run from the repository root with both historical revisions and a local orch build.
set -euo pipefail
binary=${1:-"$PWD/target/release/orch"}
tmp=$(mktemp -d)
tmp=$(cd "$tmp" && pwd -P)
trap 'rm -rf "$tmp"' EXIT
export PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin
git show 321e7be7:coordinator/watchers/update_check.py > "$tmp/update_check.py"
git clone -q --shared --bare . "$tmp/origin"
tree=$(git rev-parse 'HEAD^{tree}')
ssh-keygen -q -t ed25519 -N "" -f "$tmp/signing"
tip=$(git -C "$tmp/origin" -c user.name=test -c user.email=test@example.org -c gpg.format=ssh -c user.signingkey="$tmp/signing" commit-tree -S "$tree" -p 321e7be7 -m release)
git -C "$tmp/origin" branch -f main "$tip"
git -C "$tmp/origin" symbolic-ref HEAD refs/heads/main

protect_clone() (
  mkdir "$tmp/protected"
  cd "$tmp/protected"
  mkdir bin
  printf '#!/bin/sh\nexit 77\n' > bin/curl
  chmod +x bin/curl
  git clone -q "$tmp/origin" repo
  cd repo
  git checkout -q -B main 321e7be7
  git pull --ff-only --quiet
  echo mine >> README.md
  if env -i HOME="$tmp/protected" PATH="$tmp/protected/bin:$PATH" ./install.sh > ../log 2>&1; then exit 1; fi
  test "$(git rev-parse HEAD)" = "$tip"
  test "$(tail -1 README.md)" = mine
  tail -1 ../log | grep -q "Bash guard is off.*git -C ~/repo checkout --no-overwrite-ignore -B main $(git rev-parse 321e7be7)"
  git add README.md
  local_tip=$(git -c user.name=test -c user.email=test@example.org commit-tree "$(git write-tree)" -p HEAD -m mine)
  git checkout -q -B main "$local_tip"
  mine=$(git rev-parse HEAD)
  if env -i HOME="$tmp/protected" PATH="$tmp/protected/bin:$PATH" ./install.sh > ../log 2>&1; then exit 1; fi
  test "$(git rev-parse HEAD)" = "$mine"
  grep -q 'checkout --no-overwrite-ignore --detach' ../log
)
protect_clone

clone_shape() (
  home="$tmp/$1"
  mkdir -p "$home/bin"
  cd "$home"
  for tool in curl launchctl herdr gh systemctl; do
    printf '#!/bin/sh\nexit 1\n' > "bin/$tool"
  done
  chmod +x bin/*
  if [ "$1" = no-log ]; then
    git clone -q -c core.logAllRefUpdates=false "$tmp/origin" repo
  elif [ "$1" = gitfile ]; then
    git clone -q --separate-git-dir="$home/metadata" "$tmp/origin" repo
  else
    git clone -q "$tmp/origin" repo
  fi
  cd repo
  git checkout -q -B main 321e7be7
  extra=()
  case "$1" in
    no-log) test ! -e .git/logs/HEAD ;;
    renamed) git remote rename origin kit ;;
    action) extra=(GIT_REFLOG_ACTION=custom) ;;
    hidden)
      git config status.showUntrackedFiles no
      echo mine > personal
      ;;
    signature)
      echo "test@example.org $(cat "$tmp/signing.pub")" > ../allowed
      git config gpg.ssh.allowedSignersFile "$home/allowed"
      git config log.showSignature true
      ;;
    post)
      printf '#!/bin/sh\nexit 1\n' > .git/hooks/post-checkout
      chmod +x .git/hooks/post-checkout
      ;;
  esac
  if env -i HOME="$home" PATH="$home/bin:$PATH" ${extra[@]+"${extra[@]}"} \
    python3 "$tmp/update_check.py" "$PWD" > ../log 2>&1; then exit 1; fi
  test "$(git rev-parse HEAD)" = "$(git rev-parse 321e7be7)"
  test -f hooks/guard-bash.py
  grep -q 'No usable download' ../log
  if [ "$1" = hidden ]; then test "$(cat personal)" = mine; fi
)
for shape in renamed no-log action hidden gitfile signature post; do
  echo "$shape"
  clone_shape "$shape"
done

snapshot() {
  find .claude -name .git -prune -o -type l -exec ls -ld {} + | sort
  find .claude -name .git -prune -o -type f -exec shasum -a 256 {} + | sort
}

run_revision() (
  export HOME="$tmp/$1-${2:-default}"
  repo="$HOME/.claude/ai-agent-orchestration"
  mkdir -p "$HOME/bin" "$HOME/.claude"
  cd "$HOME"
  for tool in launchctl systemctl gh herdr open claude codex; do
    printf '#!/bin/sh\nexit 1\n' > "bin/$tool"
  done
  cat > bin/curl << 'CURL'
#!/bin/bash
set -eu
test -f "$HOME/.claude/hooks/guard-bash.py" || exit 55
while [ "$1" != -o ]; do shift; done
if [ "$CASE" = rollback ]; then BINARY="$HOME/bin/refusal"; fi
case "$CASE:$3" in
  missing:*) exit 22 ;;
  kill:*) kill -TERM "$PPID"; exit 1 ;;
  *:*.sha256) shasum -a 256 "$BINARY" > "$2" ;;
  cut:*) echo partial > "$2"; exit 18 ;;
  *) cp "$BINARY" "$2" ;;
esac
CURL
  cat > bin/refusal << 'REFUSAL'
#!/bin/sh
echo 'orch: plugin failed.' >&2
echo 'Incomplete rollback. Backups at /fixture/backups.' >&2
exit 1
REFUSAL
  chmod +x bin/*
  if [ "$#" = 2 ]; then
    repo="$HOME/my kit"
    printf '[install]\nrepo_path = "~/my kit"\n' > .claude/orchestration.toml
  fi
  git clone -q "$tmp/origin" "$repo"
  git -C "$repo" checkout -q -B main "$1"
  exec < /dev/null
  isolated() {
    env -i HOME="$HOME" PATH="$HOME/bin:$PATH" ORCH_HOME="$HOME/.orch" CODEX_HOME="$HOME/.codex" \
      CLAUDE_CONFIG_DIR="$HOME/.claude" XDG_CONFIG_HOME="$HOME/.config" HERDR_SOCKET_PATH="$HOME/socket" \
      ORCH_REPO_URL="$tmp/origin" ORCH_WATCHERS_SERVICE=0 ORCH_ENV=none TMPDIR="$HOME" \
      CASE="$scenario" BINARY="$binary" "$@"
  }
  event='{"cwd":"/","tool_name":"Bash","tool_input":{"command":"git push origin main"}}'
  scenario=install
  isolated /bin/bash "$repo/install.sh" --stage=link > install.log || {
    tail install.log; exit 1
  }
  printf '\n# bridge fixture setting\n' >> .claude/orchestration.toml
  cp .claude/settings.json original-settings
  if [ "$#" = 2 ]; then
    custom_checkout "$2" "$repo" "$event"
    return
  fi
  for scenario in missing cut refuse rollback kill intel links recover success; do
    echo "$1 $scenario"
    if [ "$scenario" = intel ]; then
      cat > bin/uname << 'UNAME'
#!/bin/sh
case "$1" in -s) echo Darwin ;; *) echo x86_64 ;; esac
UNAME
      chmod +x bin/uname
    fi
    if [ "$scenario" = refuse ]; then
      mkdir -p .orch
      touch .orch/setup
    fi
    if [ "$scenario" = rollback ]; then
      ln -s missing .local/bin/orch
    fi
    if [ "$scenario" = recover ]; then
      printf '#!/bin/sh\ntouch .git/index.lock\n' > "$repo/.git/hooks/post-merge"
      chmod +x "$repo/.git/hooks/post-merge"
    fi
    snapshot > before
    code=0
    if [ "$scenario" = links ]; then
      isolated /bin/bash "$repo/install.sh" --links-only > update.log 2>&1 || code=$?
      grep -q 'old checkout is restored' update.log || {
        tail update.log; exit 1
      }
    else
      isolated python3 "$tmp/update_check.py" "$repo" > update.log 2>&1 || code=$?
    fi
    case "$scenario" in
      missing | cut | kill) grep -q 'No usable download' update.log ;;
      intel) grep -q 'Intel Macs are unsupported' update.log ;;
      refuse)
        grep -m1 -E '^(error:|fatal:|ERROR:|REFUSED:)' update.log | grep -q 'Not a directory'
        test ! -e .local/bin/orch && test ! -e .local/bin/.orch.installed
        ;;
      recover)
        unlink "$repo/.git/hooks/post-merge"
        unlink "$repo/.git/index.lock"
        recovery=$(sed -n 's/^ERROR: .*then run //p' update.log)
        isolated bash -c "$recovery"
        test "$(git -C "$repo" branch --show-current)" = main
        ;;
      rollback)
        grep -q '^ERROR: .*orch.previous' update.log
        test "$(readlink .local/bin/orch.previous)" = missing
        grep -m1 -E '^(error:|fatal:|ERROR:|REFUSED:)' update.log | grep -q 'plugin failed. Incomplete rollback. Backups at /fixture/backups'
        ;;
      success) grep '^@step done ' update.log | tail -1 | grep -q 'Add ~/.local/bin.*PATH.*Restart Herdr.*Trust.*Codex.*/hooks' ;;
    esac
    if [ "$scenario" = success ]; then
      test "$code" = 0
      test "$(grep -c '^Done: .* linked,' update.log)" = 1
      if grep -qx 'Run orch setup' update.log; then exit 1; fi
      hook=$(python3 -c 'import json
groups = json.load(open(".claude/settings.json"))["hooks"]["PreToolUse"]
print(next(h["command"] for g in groups for h in g["hooks"] if "orch guard" in h["command"]))')
      guard=0
      isolated bash -c "$hook" <<< "$event" || guard=$?
      test "$guard" = 2
      grep -q 'bridge fixture setting' .orch/settings.toml
      git -C "$repo" checkout -q -B main origin/main
      if isolated .local/bin/orch uninstall --yes --restore-legacy > recovery.log 2>&1; then exit 1; fi
      grep '^git -C ' recovery.log | isolated bash -e
      test "$(git -C "$repo" branch --show-current)" = main
      test "$(git -C "$repo" rev-parse HEAD)" = "$(git -C "$repo" rev-parse "$1^{commit}")"
      isolated .local/bin/orch uninstall --yes --restore-legacy > uninstall.log
      cmp original-settings .claude/settings.json
      test ! -e .local/bin/orch
      guard=0
      isolated python3 .claude/hooks/guard-bash.py <<< "$event" || guard=$?
      test "$guard" = 2
      isolated python3 "$tmp/update_check.py" "$repo" > repeat.log 2>&1
      grep -q '^Done: .* linked,' repeat.log
    else
      test "$code" != 0
      test ! -e .orch/setup/install.json
      test "$(git -C "$repo" rev-parse HEAD)" = "$(git -C "$repo" rev-parse "$1^{commit}")"
      snapshot > after
      diff -u before after
      guard=0
      echo "$event" | env -i HOME="$HOME" PATH="$HOME/bin:$PATH" python3 .claude/hooks/guard-bash.py || guard=$?
      test "$guard" = 2
    fi
    if [ "$scenario" = intel ]; then unlink bin/uname; fi
    if [ "$scenario" = refuse ]; then unlink .orch/setup; fi
  done
)
custom_checkout() {
  local guard=0 repo=$2 event=$3
  echo "custom $1"
  git -C "$repo" branch personal
  git -C "$repo" worktree add -q -b topic "$PWD/topic"
  echo work >> topic/README.md
  git -C "$repo" worktree list --porcelain > worktrees
  git -C "$repo" branch -v --no-abbrev > branches
  echo mine >> "$repo/README.md"
  if isolated python3 "$tmp/update_check.py" "$repo" > dirty.log 2>&1; then exit 1; fi
  grep -q 'local changes' dirty.log
  test "$(tail -1 "$repo/README.md")" = mine
  test ! -e .local/bin/orch
  test -f .claude/hooks/guard-bash.py
  git -C "$repo" restore README.md
  if [ "$1" = manual ]; then
    isolated bash "$repo/install.sh" > update.log
  else
    isolated python3 "$repo/coordinator/watchers/update_check.py" "$repo" --with-tools <<< '{"notify":true}' > update.log
  fi
  grep -q 'and restoration' update.log
  isolated python3 .claude/hooks/guard-bash.py <<< "$event" || guard=$?
  test "$guard" = 2
  isolated .local/bin/orch uninstall --yes --restore-legacy > uninstall.log
  cmp original-settings .claude/settings.json
  git -C "$repo" worktree list --porcelain | diff worktrees -
  git -C "$repo" branch -v --no-abbrev | diff branches -
  test "$(tail -1 topic/README.md)" = work
}

run_revision 321e7be7 popup
run_revision 321e7be7 manual
for rev in 321e7be7 v1.2.1; do
  run_revision "$rev"
done
