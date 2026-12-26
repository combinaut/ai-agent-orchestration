#!/bin/bash
# Run with both historical revisions and a local orch build.
set -euo pipefail
root=$PWD
binary=${1:-"$root/target/debug/orch"}
tmp=$(mktemp -d)
tmp=$(cd "$tmp" && pwd -P)
trap 'rm -rf "$tmp"' EXIT
git clone -q --bare --shared . "$tmp/origin"
git -C "$tmp/origin" branch -f main HEAD
git -C "$tmp/origin" symbolic-ref HEAD refs/heads/main

check_checkout() {
  local commit local_tip
  commit=$(git -C "$repo" rev-parse HEAD)
  git -C "$repo" checkout -q v1.2.1
  git -C "$repo" branch -f main "$(git -C "$repo" rev-list --ancestry-path --reverse "$commit..origin/main" | sed -n '1p')"
  if "${isolated[@]}" orch uninstall --yes --restore-legacy > out 2>&1; then exit 1; fi
  grep -Fq "git -C $repo checkout --no-overwrite-ignore -B main $commit" out
  grep "^git " out | "${isolated[@]}" bash -e
  test "$(git -C "$repo" branch --show-current)" = main
  git -C "$repo" rm -q statusline-command.sh
  git -C "$repo" -c user.name=test -c user.email=test@example.org commit --allow-empty -qm personal
  local_tip=$(git -C "$repo" rev-parse HEAD)
  echo /statusline-command.sh >> "$repo/.git/info/exclude"
  printf 'personal\0data\n' > personal
  cp personal "$repo/statusline-command.sh"
  git -C "$repo" check-ignore -q statusline-command.sh
  if "${isolated[@]}" orch uninstall --yes --restore-legacy > out 2>&1; then exit 1; fi
  grep -Fq "on no branch" out
  if grep "^git " out | "${isolated[@]}" bash -e; then exit 1; fi
  cmp personal "$repo/statusline-command.sh"
  rm "$repo/statusline-command.sh"
  grep -Fq "git -C $repo checkout --no-overwrite-ignore $commit" out
  grep "^git " out | "${isolated[@]}" bash -e
  test "$(git -C "$repo" rev-parse main)" = "$local_tip"
  test -z "$(git -C "$repo" branch --show-current)"
  mv "$repo" moved
  if "${isolated[@]}" orch uninstall --yes --restore-legacy > out 2>&1; then exit 1; fi
  grep -Fq "git clone $tmp/origin $repo" out
  grep "^git " out | "${isolated[@]}" bash -e
  test "$(git -C "$repo" branch --show-current)" = main
  test "$(git -C "$repo" rev-parse HEAD)" = "$commit"
  mv "$repo/statusline-command.sh" script
  if "${isolated[@]}" orch uninstall --yes --restore-legacy > out 2>&1; then exit 1; fi
  grep -Fq 'statusline-command.sh' out
  mv script "$repo/statusline-command.sh"
}

trial() (
  local rev=$1 mode=$2 guard=0 instructions=.claude
  export HOME="$tmp/$rev-$mode"
  mkdir -p "$HOME/bin" "$HOME/.local/bin"
  cd "$HOME"
  for tool in launchctl systemctl herdr gh open claude codex agy security; do
    printf '#!/bin/sh\nexit 1\n' > "bin/$tool"
  done
  chmod +x bin/*
  isolated=(env -i HOME="$HOME" PATH="$HOME/bin:$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
    ORCH_HOME="$HOME/.orch" CODEX_HOME="$HOME/.codex" CLAUDE_CONFIG_DIR="$HOME/.claude"
    XDG_CONFIG_HOME="$HOME/.config" HERDR_SOCKET_PATH="$HOME/socket" ORCH_REPO_URL="$tmp/origin"
    ORCH_WATCHERS_SERVICE=0 ORCH_ENV=none TMPDIR="$HOME")
  if [ "$mode" = linked ]; then
    mkdir dotc
    instructions=dotc
    ln -s "$HOME/dotc" .claude
  fi
  repo="$HOME/.claude/ai-agent-orchestration"
  if [ "$mode" = alias ]; then
    mkdir .claude
    ln -s "$HOME/kit" "$repo"
    repo="$HOME/kit"
  fi
  git clone -q "$tmp/origin" "$repo"
  git -C "$repo" checkout -q -B main "$rev"
  echo "# Personal instructions" > .claude/CLAUDE.md
  "${isolated[@]}" /bin/bash "$repo/install.sh" --stage=link < /dev/null > install.log
  mkdir -p .claude/coordinator/questions
  echo old > .claude/coordinator/questions/old
  echo old > .claude/coordinator/user-todo.md
  if [ "$mode" = outside ]; then
    mv .claude/settings.json "$tmp/external"
    ln -s "$tmp/external" .claude/settings.json
  fi
  cp .claude/CLAUDE.md original-claude
  cp .claude/settings.json before
  cp "$binary" .local/bin/orch
  if [ "$mode" = interrupt ]; then
    "${isolated[@]}" orch setup < /dev/null > setup.log &
    pid=$!
    deadline=$((SECONDS + 60))
    until [ -L .claude/coordinator/questions ]; do
      kill -0 "$pid"
      if [ "$SECONDS" -ge "$deadline" ]; then
        kill -TERM "$pid"
        exit 1
      fi
    done
    kill -TERM "$pid"
    if wait "$pid"; then exit 1; fi
  fi
  "${isolated[@]}" orch setup < /dev/null > setup.log
  if [ "$mode" = outside ]; then
    grep -Fq "cannot restore $tmp/external" setup.log
    if "${isolated[@]}" orch uninstall --yes --restore-legacy > out 2>&1; then exit 1; fi
    grep -Fq "outside HOME" out
    grep -Fq "orch uninstall --yes" out
    test -f .orch/setup/install.json
    "${isolated[@]}" orch uninstall --yes > out
    "${isolated[@]}" /bin/bash "$repo/install.sh" --stage=link < /dev/null > reinstall.log
    test -f .claude/hooks/guard-bash.py
    echo "$rev $mode passed"
    return
  fi
  if [ "$mode" = brew ]; then
    mkdir -p Cellar/orch/1/bin
    mv .local/bin/orch Cellar/orch/1/bin/
    ln -s "$HOME/Cellar/orch/1/bin/orch" bin/orch
    "${isolated[@]}" Cellar/orch/1/bin/orch uninstall --yes > out
    if grep -q 'orch binary' out; then exit 1; fi
    grep -q 'brew uninstall orch' out
    test -x Cellar/orch/1/bin/orch
    return
  fi
  if [ "$mode" = trial ]; then
    jq 'del(.legacy)' .orch/setup/install.json > record
    mv record .orch/setup/install.json
    "${isolated[@]}" orch setup < /dev/null > retry.log
    grep -q 'for existing sessions' retry.log
    if grep -q 'and restoration' retry.log; then exit 1; fi
    echo "$rev $mode passed"
    return
  fi
  grep -q 'and restoration' setup.log
  for path in .agents .claude .gemini/config/plugins/ai-agent-orchestration; do
    test ! -L "$path/skills/todo-panel"
  done
  "${isolated[@]}" orch setup < /dev/null > retry.log
  if [ "$rev-$mode" = 321e7be7-normal ]; then check_checkout; fi
  echo new > .orch/state/todo/user-todo.md
  echo new > .orch/state/questions/new
  echo "# newer instructions" >> .claude/CLAUDE.md
  echo "# new" >> .codex/AGENTS.md
  if [ "$mode" = alias ]; then
    ln -s "$HOME/mine" .local/bin/orch.previous
    jq '.legacy.plugins.test = "fixture"' .orch/setup/install.json > record
    mv record .orch/setup/install.json
    if "${isolated[@]}" orch uninstall --yes --restore-legacy > out 2>&1; then exit 1; fi
    grep -q 'Start Herdr' out
    echo "# after interruption" >> .claude/CLAUDE.md
    printf '#!/bin/sh\nexit 0\n' > bin/herdr
  fi
  if [ "$mode" = interrupt ]; then
    cp before .claude/settings.json
    printf 'yes\nyes\n' | "${isolated[@]}" orch uninstall > out
    if grep -F "Kept hook settings in $HOME/.claude/settings.json" out; then exit 1; fi
    test "$(grep -o 'Restore the old kit' out | wc -l)" -eq 1
  else
    "${isolated[@]}" orch uninstall --yes --restore-legacy < /dev/null > out
  fi
  if [ "$rev-$mode" = 321e7be7-normal ]; then
    cp "$binary" .local/bin/orch
    local archives=(orch-after-*)
    test "${#archives[@]}" = 1
    ln -s 0 "${archives[0]}/orch/setup/install.lock"
    "${isolated[@]}" orch uninstall --yes --restore-legacy < /dev/null > out
    test ! -e .local/bin/orch
    grep -q 'Current work saved in' out
  fi
  if [ "$mode" = alias ]; then
    grep -q "after interruption" orch-after-*/files/.claude/CLAUDE.md.1
    test ! -L .claude/worker-reports/machine-rules.md.1
    if grep -q 'the link was replaced' out; then exit 1; fi
    grep -Fq 'orch.previous' out
    test "$(readlink .local/bin/orch.previous)" = "$HOME/mine"
  fi
  cmp .claude/settings.json before
  cmp .claude/CLAUDE.md original-claude
  grep -q "newer instructions" orch-after-*/files/"$instructions"/CLAUDE.md
  grep -q old .claude/coordinator/user-todo.md
  grep -q old .claude/coordinator/questions/old
  grep -q new orch-after-*/orch/state/todo/user-todo.md
  grep -q new orch-after-*/orch/state/questions/new
  grep -q new orch-after-*/files/.codex/AGENTS.md
  if [ -d "$repo/skills/todo-panel" ]; then
    for path in .agents .claude .gemini/config/plugins/ai-agent-orchestration; do
      test -f "$path/skills/todo-panel/SKILL.md"
    done
  fi
  while read -r path; do test -e "$path" || {
    echo "Missing $path"; exit 1
  }; done < .claude/.orch-links
  echo '{"cwd":"/","tool_name":"Bash","tool_input":{"command":"git push origin main"}}' |
    "${isolated[@]}" python3 .claude/hooks/guard-bash.py || guard=$?
  test "$guard" = 2
  echo "$rev $mode passed"
)
trial 321e7be7 alias
for revision in 321e7be7 v1.2.1; do
  trial "$revision" normal
  trial "$revision" interrupt
done
trial 321e7be7 linked
trial 321e7be7 outside
trial 321e7be7 trial
trial 321e7be7 brew
