#!/usr/bin/env bats

@test "suite setup protects a file without test helpers" {
  [ "$(command -v launchctl)" = "$BATS_SERVICE_STUB_BIN/launchctl" ]
  [ "$(command -v systemctl)" = "$BATS_SERVICE_STUB_BIN/systemctl" ]
  [ "$(command -v herdr)" = "$BATS_SERVICE_STUB_BIN/herdr" ]
}

# Runs one installer test in a nested suite under the caller's environment.
nested_first_run() {
  run env "$@" bats --filter '^first run on a terminal asks for empty keys' "$BATS_TEST_DIRNAME/first-run.bats" 3>&-
}

@test "suite setup keeps installer tests out of the caller's ORCH_CONFIG" {
  printf '# caller config\n' >"$BATS_TEST_TMPDIR/caller.toml"
  cp "$BATS_TEST_TMPDIR/caller.toml" "$BATS_TEST_TMPDIR/caller.toml.orig"
  nested_first_run ORCH_CONFIG="$BATS_TEST_TMPDIR/caller.toml"
  cmp "$BATS_TEST_TMPDIR/caller.toml.orig" "$BATS_TEST_TMPDIR/caller.toml"
  [ "$status" -eq 0 ]
}

@test "suite setup keeps installer tests off the caller's CODEX_HOME" {
  mkdir "$BATS_TEST_TMPDIR/codex"
  printf 'model = "caller-model"\n' >"$BATS_TEST_TMPDIR/codex/config.toml"
  nested_first_run CODEX_HOME="$BATS_TEST_TMPDIR/codex"
  [ "$status" -eq 0 ]
}

@test "suite setup keeps fixture git steps off the caller's GIT_INDEX_FILE" {
  git init -q "$BATS_TEST_TMPDIR/caller"
  printf 'caller\n' >"$BATS_TEST_TMPDIR/caller/caller.txt"
  GIT_INDEX_FILE="$BATS_TEST_TMPDIR/caller.index" git -C "$BATS_TEST_TMPDIR/caller" add caller.txt
  cp "$BATS_TEST_TMPDIR/caller.index" "$BATS_TEST_TMPDIR/caller.index.orig"
  nested_first_run GIT_INDEX_FILE="$BATS_TEST_TMPDIR/caller.index"
  cmp "$BATS_TEST_TMPDIR/caller.index.orig" "$BATS_TEST_TMPDIR/caller.index"
  [ "$status" -eq 0 ]
}
