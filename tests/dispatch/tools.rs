pub(super) const COMMANDS: [(&str, &str); 5] = [
    ("git", GIT),
    ("gh", GH),
    ("mux", MUX),
    ("codex", CODEX),
    ("heavy-slot", SLOT),
];
const GIT: &str = r#"
echo "$*" >> "$HOME/log"
case "$*" in
 *"remote get-url "*)
    [ "$4" = get-url ] || exit 1
    if [ -f "$2/remote" ]; then file="$2/remote"; else file="$HOME/remote"; fi
    [ "$5" = "$(/bin/cat "$file")" ] || exit 1
    echo git@github.com:acme/app.git ;;
 *"--show-toplevel"*) echo "$(cd "$HOME" && pwd -P)" ;;
 *"fetch -q -- https:"*) [ -f "$HOME/fail-fork" ] || : > "$HOME/fetched" ;;
 *"fetch -q -- "*) [ ! -f "$HOME/fail-base" ] ;;
 *"cat-file -e"*) [ ! -f "$HOME/missing" ] || [ -f "$HOME/fetched" ] ;;
 *"worktree remove"*) [ ! -e "$HOME/dirty" ] ;;
 *"worktree add"*) for arg do case "$arg" in */worktrees/rev1) /bin/mkdir "$arg";; esac; done; [ -z "$BREAK_CONFIG" ] || { /bin/mkdir -p "$HOME/.orch" && printf '[' > "$HOME/.orch/settings.toml"; } ;;
 *"ls-tree"*) [ ! -s "$HOME/policy" ] || echo .orchestration.toml ;;
 *"show "*) /bin/cat "$HOME/policy" ;;
 *"merge-base"*) echo "$BASE" ;;
esac
"#;
const GH: &str = r#"
if [ "$2" = graphql ]; then
    end=$(( $(/bin/date +%s) + 5 ))
    found=0
    while [ "$(/bin/date +%s)" -lt "$end" ]; do
        if /usr/bin/grep -q gh_pid "$GITHUB_POLL_HOLDER" 2>/dev/null; then
            echo '{"since":0,"monotonic":0}' > "$GITHUB_POLL_HOLDER"
            found=1
            break
        fi
        /bin/sleep 0.02
    done
    [ "$found" = 1 ] || { echo "gh_pid missing from $GITHUB_POLL_HOLDER" >&2; exit 1; }
fi
case "$*" in
 *".data.viewer.login"*) echo me ;;
 *graphql*) echo '[{"data":{"search":{"nodes":' ; /bin/cat "$HOME/search"; echo '}}}]' ;;
 "api user --jq"*) echo me ;;
 "api user") echo '{"login":"me"}' ;;
 *"/reviews")
    if [ -f "$HOME/prompt" ]; then
        [ -z "$PARTIAL" ] || { echo '[[],'; exit 1; }
        if [ -n "$NONE" ]; then
            echo "[[{\"user\":{\"login\":\"other\"},\"submitted_at\":\"now\",\"commit_id\":\"$HEAD\"},{\"user\":{\"login\":\"me\"},\"submitted_at\":\"now\",\"commit_id\":\"other\"}],[{\"user\":{\"login\":\"me\"},\"submitted_at\":null,\"commit_id\":\"$HEAD\"}]]"
            exit
        elif [ -f "$HOME/submitted" ]; then
            /bin/cat "$HOME/submitted"
            exit
        else
            echo "[[],[{\"user\":{\"login\":\"me\"},\"id\":2,\"state\":\"${STATE:-APPROVED}\",\"submitted_at\":\"today\",\"commit_id\":\"$HEAD\"}]]"
            exit
        fi
    fi
    [ -z "$SNAPSHOT" ] || exit 1
    echo "[[{\"user\":{\"login\":\"me\"},\"id\":1,\"state\":\"COMMENTED\",\"submitted_at\":\"old\",\"commit_id\":\"$HEAD\"}]]" ;;
 *"/comments") /bin/cat "$HOME/comments" ;;
 *".base.ref") [ -z "$BAD_BASE" ] || exit 1; echo main ;;
 *"@tsv") /bin/cat "$HOME/fork" ;;
 *"/pulls/1")
    echo gate >> "$HOME/log"
    [ -z "$OFFLINE" ] || exit 1
    if [ -f "$HOME/prompt" ] && [ -n "$OUTAGE" ]; then exit 1; fi
    echo "{\"head\":{\"sha\":\"$HEAD\"},\"base\":{\"sha\":\"$BASE\",\"ref\":\"main\"},\"user\":{\"login\":\"me\"}}" ;;
 *) exit 1 ;;
esac
"#;
const MUX: &str = r#"
echo "$*" >> "$HOME/log"
case "$1 $2" in
 "pane split") echo '{"result":{"pane":{"pane_id":"w9-p2"}}}' ;;
 "pane close") [ -z "$CLOSE_FAIL" ] ;;
 "agent read")
    if [ -f "$HOME/prompt" ]; then [ -z "$UNREADABLE" ] || exit 1; echo "$FINDING"
    elif [ -f "$HOME/update" ]; then echo "$AFTER"
    else echo "$SCREEN"; : > "$HOME/update"; fi ;;
 "agent wait") [ ! -f "$HOME/prompt" ] || [ -z "$BUSY" ] ;;
 "agent get") echo '{"result":{"agent":{"agent":"codex","agent_session":{"value":"reviewer"},"pane_id":"w9-p2"}}}' ;;
 *) echo '{"result":{}}' ;;
esac
"#;
const CODEX: &str = r#"
[ "$1 $2 $3 $4" = "queue --thread reviewer --message" ] || exit 1
if [ -n "$REJECT" ]; then echo '{"error":{"code":"agent_blocked"}}'; exit 1; fi
echo "$5" > "$HOME/prompt"
exit "${PROMPT_STATUS:-0}"
"#;
const SLOT: &str = r#"
echo "$PWD $HERDR_PANE_ID $*" >> "$HOME/log"
echo "RECORD_ID aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
echo "COMMENT $URL#issuecomment-9"
echo "OK open_fix=2"
[ -z "$BREAK_AFTER_PREFLIGHT" ] || { /bin/mkdir -p "$HOME/.orch" && printf '[' > "$HOME/.orch/settings.toml"; }
exit "${SWEEP_EXIT:-0}"
"#;
