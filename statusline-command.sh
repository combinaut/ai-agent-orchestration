#!/bin/bash
# Claude Code status line: model, cwd, git branch, output style, context remaining, AI usage summary.
input=$(cat)

model=$(echo "$input" | jq -r '.model.display_name // empty')
dir=$(echo "$input" | jq -r '.workspace.current_dir // empty')
style=$(echo "$input" | jq -r '.output_style.name // empty')
remaining=$(echo "$input" | jq -r '.context_window.remaining_percentage // empty')
session_id=$(echo "$input" | jq -r '.session_id // empty')
tokens=$(echo "$input" | jq -r '.context_window.current_usage // empty | try (((.input_tokens // 0) + (.cache_creation_input_tokens // 0) + (.cache_read_input_tokens // 0)) | if type == "number" and . == floor then . else empty end) catch empty')

# Context sensors for the Coordinator: token count and remaining percentage per session.
if [ -n "$session_id" ] && [ -n "$remaining" ]; then
  { mkdir -p "$HOME/.claude/context-usage" && printf '%s\n' "$remaining" > "$HOME/.claude/context-usage/$session_id"; } 2>/dev/null \
    || echo "statusline: cannot write $HOME/.claude/context-usage/$session_id" >&2
fi

if [ -n "$session_id" ] && [ -n "$tokens" ]; then
  { mkdir -p "$HOME/.claude/context-usage" && printf '%s\n' "$tokens" > "$HOME/.claude/context-usage/$session_id.tokens"; } 2>/dev/null \
    || echo "statusline: cannot write $HOME/.claude/context-usage/$session_id.tokens" >&2
fi

# The usage sensor stores reported limits and cumulative session cost.
if [ -n "$session_id" ]; then
  usage=$(echo "$input" | jq -c '{
    model: .model.id,
    cost_usd: .cost.total_cost_usd,
    seven_day_pct: .rate_limits.seven_day.used_percentage,
    seven_day_resets_at: .rate_limits.seven_day.resets_at,
    five_hour_pct: .rate_limits.five_hour.used_percentage,
    five_hour_resets_at: .rate_limits.five_hour.resets_at,
    spend_limit_pct: .rate_limits.spend_limit.used_percentage,
    spend_limit_resets_at: .rate_limits.spend_limit.resets_at
  } | with_entries(select(.value != null))' 2>/dev/null)
  if [ -n "$usage" ] && [ "$usage" != "{}" ]; then
    tmp=
    { mkdir -p "$HOME/.claude/context-usage" && tmp=$(mktemp "$HOME/.claude/context-usage/.$session_id.usage.XXXXXX") \
      && printf '%s\n' "$usage" > "$tmp" && mv "$tmp" "$HOME/.claude/context-usage/$session_id.usage"; } 2>/dev/null \
      || { [ -z "$tmp" ] || rm -f "$tmp"; echo "statusline: cannot write $HOME/.claude/context-usage/$session_id.usage" >&2; }
  fi
fi

# Model metadata for worker hard-limit clamping.
if [ -n "$session_id" ]; then
  for field in window model; do
    case $field in
      window) value=$(echo "$input" | jq -r '.context_window.context_window_size // empty') ;;
      model) value=$(echo "$input" | jq -r '.model.id // empty') ;;
    esac
    sensor="$HOME/.claude/context-usage/$session_id.$field"
    if [ -n "$value" ]; then
      # Publish in the same directory so a watcher sees a complete old or new value.
      sensor_tmp=
      if mkdir -p "$(dirname "$sensor")" && sensor_tmp=$(mktemp "$sensor.tmp.XXXXXX"); then
        { printf '%s\n' "$value" >"$sensor_tmp" && mv -f "$sensor_tmp" "$sensor"; } 2>/dev/null || rm -f "$sensor_tmp"
      fi
    else
      rm -f "$sensor"
    fi
  done
fi

# Extract the [...] slice of a top-level "blocks = [...]" entry from an inline table "{ ... }".
extract_inline_blocks_array() {
  local s=$1 i n ch q="" depth=0 start=1 seg lhs rhs
  s=${s#\{}
  n=${#s}
  for ((i = 0; i <= n; i++)); do
    ch=""
    [ "$i" -lt "$n" ] && ch=${s:i:1}
    if [ -n "$q" ]; then
      if [ "$q" = '"' ] && [ "$ch" = "\\" ] && [ $((i + 1)) -lt "$n" ]; then
        i=$((i + 1))
      elif [ "$ch" = "$q" ]; then
        q=""
      fi
      continue
    fi
    case $ch in
      \"|\') q=$ch ;;
      \[|\{) depth=$((depth + 1)) ;;
      \]) depth=$((depth - 1)) ;;
      \})
        if [ "$depth" -eq 0 ]; then
          seg=${s:start-1:i-start+1}
          start=$((i + 2))
          break
        fi
        depth=$((depth - 1))
        ;;
      ,|'')
        if [ "$depth" -eq 0 ]; then
          seg=${s:start-1:i-start+1}
          start=$((i + 2))
          if [[ "$seg" == *=* ]]; then
            lhs=${seg%%=*}
            rhs=${seg#*=}
            lhs=${lhs#"${lhs%%[!$' \t']*}"}
            lhs=${lhs%"${lhs##*[!$' \t']}"}
            rhs=${rhs#"${rhs%%[!$' \t']*}"}
            case $lhs in
              blocks|\"blocks\"|\'blocks\')
                [ "${rhs:0:1}" = "[" ] || return 1
                printf '%s' "$rhs"
                return 0
                ;;
            esac
          fi
        fi
        ;;
    esac
  done
  if [ -n "${seg:-}" ] && [[ "$seg" == *=* ]]; then
    lhs=${seg%%=*}
    rhs=${seg#*=}
    lhs=${lhs#"${lhs%%[!$' \t']*}"}
    lhs=${lhs%"${lhs##*[!$' \t']}"}
    rhs=${rhs#"${rhs%%[!$' \t']*}"}
    case $lhs in
      blocks|\"blocks\"|\'blocks\')
        [ "${rhs:0:1}" = "[" ] || return 1
        printf '%s' "$rhs"
        return 0
        ;;
    esac
  fi
  return 1
}

# Parse statusline.blocks from orchestration.toml in pure Bash (no subprocesses).
# Replaces blocks=() when configured.
load_statusline_blocks() {
  local cfg=${ORCH_CONFIG:-$HOME/.claude/orchestration.toml}
  local cfg_text=""
  [ -f "$cfg" ] || return 0
  IFS= read -r -d '' cfg_text <"$cfg" || [ -n "$cfg_text" ] || return 0
  [[ "$cfg_text" == *statusline* ]] || return 0

  local table="" in_arr=0 ml="" line trimmed clean hdr lhs rhs tpart kpart matched
  local i n ch q arr_q="" out item=""
  local -a parsed=()
  while IFS= read -r line || [ -n "$line" ]; do
    line=${line%$'\r'}
    if [ -z "$ml" ]; then
      trimmed=${line#"${line%%[!$' \t']*}"}
      case $trimmed in
        ""|\#*) continue ;;
      esac
      if [ "$in_arr" -eq 0 ] && [ "${trimmed:0:1}" != "[" ] && [ "$table" != "statusline" ] && [ -n "$table" ] && [[ "$trimmed" != *'"""'* ]] && [[ "$trimmed" != *"'''"* ]]; then
        continue
      fi
    fi

    # Strip comments and track triple-quoted multi-line strings.
    if [ -z "$ml" ] && [[ "$line" != *'#'* ]] && [[ "$line" != *'"""'* ]] && [[ "$line" != *"'''"* ]]; then
      clean=$line
    else
      out=""
      q=""
      n=${#line}
      for ((i = 0; i < n; i++)); do
        ch=${line:i:1}
        if [ -n "$ml" ]; then
          if [ "$ml" = '"""' ] && [ "$ch" = "\\" ]; then
            i=$((i + 1))
            continue
          fi
          if [ "${line:i:3}" = "$ml" ]; then
            while [ "${line:i+3:1}" = "${ml:0:1}" ]; do
              i=$((i + 1))
            done
            ml=""
            i=$((i + 2))
          fi
          continue
        fi
        if [ -n "$q" ]; then
          out+=$ch
          if [ "$q" = '"' ] && [ "$ch" = "\\" ] && [ $((i + 1)) -lt "$n" ]; then
            i=$((i + 1))
            out+=${line:i:1}
          elif [ "$ch" = "$q" ]; then
            q=""
          fi
          continue
        fi
        if [ "${line:i:3}" = '"""' ] || [ "${line:i:3}" = "'''" ]; then
          ml=${line:i:3}
          i=$((i + 2))
          continue
        fi
        if [ "$ch" = '"' ] || [ "$ch" = "'" ]; then
          q=$ch
          out+=$ch
          continue
        fi
        if [ "$ch" = "#" ]; then
          break
        fi
        out+=$ch
      done
      clean=$out
    fi

    clean=${clean#"${clean%%[!$' \t']*}"}
    clean=${clean%"${clean##*[!$' \t']}"}
    [ -n "$clean" ] || continue

    if [ "$in_arr" -eq 0 ]; then
      if [ "${clean:0:1}" = "[" ]; then
        if [ "${clean:0:2}" = "[[" ] || [ "${clean:${#clean}-1:1}" != "]" ]; then
          table="__other__"
          continue
        fi
        hdr=${clean:1:${#clean}-2}
        hdr=${hdr#"${hdr%%[!$' \t']*}"}
        hdr=${hdr%"${hdr##*[!$' \t']}"}
        case $hdr in
          *.*) table="__other__" ;;
          statusline|\"statusline\"|\'statusline\') table="statusline" ;;
          *) table="__other__" ;;
        esac
        continue
      fi
      if [ "$table" != "statusline" ] && [ -n "$table" ]; then
        continue
      fi
      [[ "$clean" == *=* ]] || continue
      lhs=${clean%%=*}
      rhs=${clean#*=}
      lhs=${lhs%"${lhs##*[!$' \t']}"}
      rhs=${rhs#"${rhs%%[!$' \t']*}"}
      matched=0
      if [ "$table" = "statusline" ]; then
        case $lhs in
          blocks|\"blocks\"|\'blocks\') matched=1 ;;
        esac
      elif [ -z "$table" ]; then
        if [[ "$lhs" == *.* ]]; then
          tpart=${lhs%%.*}
          kpart=${lhs#*.}
          tpart=${tpart%"${tpart##*[!$' \t']}"}
          kpart=${kpart#"${kpart%%[!$' \t']*}"}
          case $tpart in
            statusline|\"statusline\"|\'statusline\')
              case $kpart in
                blocks|\"blocks\"|\'blocks\') matched=1 ;;
              esac
              ;;
          esac
        else
          case $lhs in
            statusline|\"statusline\"|\'statusline\')
              if [ "${rhs:0:1}" = "{" ] && rhs=$(extract_inline_blocks_array "$rhs"); then
                matched=1
              fi
              ;;
          esac
        fi
      fi
      if [ "$matched" -eq 1 ] && [ "${rhs:0:1}" = "[" ]; then
        in_arr=1
        parsed=()
        arr_q=""
        item=""
        clean=${rhs:1}
      else
        continue
      fi
    fi

    # Accumulate array items across lines until the closing "]".
    n=${#clean}
    for ((i = 0; i < n; i++)); do
      ch=${clean:i:1}
      if [ -n "$arr_q" ]; then
        if [ "$arr_q" = '"' ] && [ "$ch" = "\\" ] && [ $((i + 1)) -lt "$n" ]; then
          i=$((i + 1))
          item+=${clean:i:1}
        elif [ "$ch" = "$arr_q" ]; then
          [ -n "$item" ] && parsed+=("$item")
          item=""
          arr_q=""
        else
          item+=$ch
        fi
      elif [ "$ch" = '"' ] || [ "$ch" = "'" ]; then
        arr_q=$ch
        item=""
      elif [ "$ch" = "]" ]; then
        blocks=(${parsed[@]+"${parsed[@]}"})
        return 0
      fi
    done
  done <<<"$cfg_text"
}

blocks=(model context repo worktree branch style usage)
if [ -n "${ORCH_STATUSLINE_BLOCKS+x}" ]; then
  blocks=()
  if [ -n "$ORCH_STATUSLINE_BLOCKS" ]; then
    IFS=',' read -r -a blocks <<<"$ORCH_STATUSLINE_BLOCKS"
  fi
else
  load_statusline_blocks
fi

need_git=0
need_ctx=0
for block in ${blocks[@]+"${blocks[@]}"}; do
  case "$block" in
    repo|worktree|branch) need_git=1 ;;
    context) need_ctx=1 ;;
  esac
done

dir_name=""
if [ "$need_git" -eq 1 ]; then
  dir_name=$(basename "$dir" 2>/dev/null)
fi

# https://host/owner/repo for an ssh, ssh:// or https remote URL, credentials dropped; fails otherwise.
web_url() {
  local u=$1 rest authority host path
  case $u in
    https://*) rest=${u#https://}; authority=${rest%%/*}; host=${authority##*@}; path=${rest#*/} ;;
    ssh://*) rest=${u#ssh://}; authority=${rest%%/*}; host=${authority##*@}; host=${host%%:*}; path=${rest#*/} ;;
    *://*) return 1 ;;
    *:*)
      # [user@]host:path. git's rule: a "/" before the first ":" makes it a local path
      [[ ${u%%:*} != */* ]] || return 1
      host=${u%%:*}; host=${host#*@}; path=${u#*:} ;;
    *) return 1 ;;
  esac
  host=$(printf '%s' "$host" | tr '[:upper:]' '[:lower:]')
  path=${path%/}; path=${path%.git}
  [[ $host == *.* && $path == */* && $path != /* && $path != \~/* && $path != *[@:]* ]] || return 1
  [[ $host != ssh.dev.azure.com ]] || return 1
  rest="https://$host/$path"
  [[ $rest =~ ^[A-Za-z0-9._~/:%+-]+$ ]] || return 1
  printf '%s' "$rest"
}

# Percent-encode everything except unreserved characters and "/".
url_encode() {
  local s=$1 out="" c i
  local LC_ALL=C
  for ((i = 0; i < ${#s}; i++)); do
    c=${s:i:1}
    case $c in
      [A-Za-z0-9._~/-]) out+=$c ;;
      *) out+=$(printf '%%%02X' "$(($(printf '%d' "'$c") & 255))") ;;
    esac
  done
  printf '%s' "$out"
}

# OSC 8 hyperlink: link TEXT to URL; plain TEXT when URL is empty.
link() {
  if [ -n "$1" ]; then printf '\033]8;;%s\a%s\033]8;;\a' "$1" "$2"; else printf '%s' "$2"; fi
}

# Run orch-usage --line in its own process group with a 1-second timeout.
run_usage_line() {
  local bin=$1 tmp pid watchdog line rc=0
  tmp=$(mktemp -d 2>/dev/null) || return 1
  set -m
  "$bin" --line >"$tmp/output" 2>/dev/null &
  pid=$!
  (
    sleep 1
    mkdir "$tmp/finished" || exit 0
    kill -TERM -- "-$pid"
    sleep 0.1
    kill -KILL -- "-$pid"
  ) >/dev/null 2>&1 &
  watchdog=$!
  set +m
  wait "$pid" 2>/dev/null || rc=$?
  if mkdir "$tmp/finished" 2>/dev/null; then
    kill -TERM -- "-$watchdog" 2>/dev/null
    wait "$watchdog" 2>/dev/null
    if [ "$rc" -eq 0 ]; then
      IFS= read -r line <"$tmp/output" || true
      [ -n "$line" ] && printf '%s' "$line"
    fi
  else
    wait "$watchdog" 2>/dev/null
    rc=124
  fi
  rm -rf "$tmp"
  return "$rc"
}

branch=""
worktree=""
repo_url=""
branch_url=""
if [ "$need_git" -eq 1 ] && [ -n "$dir" ] && git -C "$dir" --no-optional-locks rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  branch=$(git -C "$dir" --no-optional-locks branch --show-current 2>/dev/null)
  toplevel=$(git -C "$dir" --no-optional-locks rev-parse --show-toplevel 2>/dev/null)
  remote=""
  remote_branch=""
  if [ -n "$branch" ]; then
    # git's own upstream rule: empty when there is no usable upstream
    IFS='|' read -r remote merge < <(git -C "$dir" --no-optional-locks for-each-ref --format='%(upstream:remotename)|%(upstream:remoteref)' "refs/heads/$branch" 2>/dev/null)
    remote_branch=${merge#refs/heads/}
    if [ "$remote" = "." ]; then remote=""; remote_branch=""; fi
  fi
  [ -n "$remote" ] || remote=origin
  remote_url=$(git -C "$dir" --no-optional-locks remote get-url "$remote" 2>/dev/null)
  if [ -n "$remote_url" ] && repo_url=$(web_url "$remote_url"); then
    if [ -n "$remote_branch" ]; then
      repo_host=${repo_url#https://}
      repo_host=${repo_host%%/*}
      repo_host=${repo_host%%:*}
      case $repo_host in
        *gitlab*) branch_url="$repo_url/-/tree/$(url_encode "$remote_branch")" ;;
        bitbucket.org) branch_url="$repo_url/src/$(url_encode "$remote_branch")" ;;
        *github*) branch_url="$repo_url/tree/$(url_encode "$remote_branch")" ;;
        *) branch_url="" ;;
      esac
    fi
  else
    repo_url=""
  fi
  if [ -n "$toplevel" ]; then
    dir_name=$(basename "$toplevel")
    # Linked worktree: git-dir differs from git-common-dir; show repo/worktree
    git_dir=$(git -C "$dir" --no-optional-locks rev-parse --absolute-git-dir 2>/dev/null)
    common_dir=$(git -C "$dir" --no-optional-locks rev-parse --path-format=absolute --git-common-dir 2>/dev/null)
    if [ -n "$git_dir" ] && [ -n "$common_dir" ] && [ "$git_dir" != "$common_dir" ]; then
      worktree=$dir_name
      dir_name=$(basename "$(dirname "$common_dir")")
    fi
  fi
fi

ctx=""
if [ "$need_ctx" -eq 1 ] && [ -n "$remaining" ]; then
  pct=$(printf '%.0f' "$remaining" 2>/dev/null || echo "$remaining")
  if [ "$pct" -le 15 ] 2>/dev/null; then
    ctx_color='1;31'
  elif [ "$pct" -le 35 ] 2>/dev/null; then
    ctx_color='1;33'
  else
    ctx_color='0;37'
  fi
  ctx=$(printf '\033[%sm%s%%\033[0m' "$ctx_color" "$pct")
  if [ -n "$tokens" ]; then
    ctx="$ctx $(printf '\033[%sm%sk\033[0m' "$ctx_color" "$(( (tokens + 500) / 1000 ))")"
  fi
fi

segments=()
seen_blocks=" "
for block in ${blocks[@]+"${blocks[@]}"}; do
  case "$seen_blocks" in *" $block "*) continue ;; esac
  seen_blocks="$seen_blocks$block "
  case "$block" in
    model)
      [ -n "$model" ] && segments+=("$(printf '\033[32m%s\033[0m' "$model")")
      ;;
    context)
      [ -n "$ctx" ] && segments+=("$ctx")
      ;;
    repo)
      [ -n "$dir_name" ] && segments+=("$(printf '\033[33m%s\033[0m' "$(link "$repo_url" "$dir_name")")")
      ;;
    worktree)
      # \xef\x90\x82 = U+F402 Nerd Font oct-repo-forked (worktree)
      [ -n "$worktree" ] && segments+=("$(printf '\033[34m\xef\x90\x82 %s\033[0m' "$(link "$branch_url" "$worktree")")")
      ;;
    branch)
      # \xee\x9c\xa5 = U+E725 Nerd Font git-branch (devicons)
      if [ -n "$branch" ] && [ -z "$worktree" ]; then
        segments+=("$(printf '\033[36m\xee\x9c\xa5 %s\033[0m' "$(link "$branch_url" "$branch")")")
      fi
      ;;
    style)
      if [ -n "$style" ] && [ "$style" != "default" ]; then
        segments+=("$(printf '\033[35m%s\033[0m' "$style")")
      fi
      ;;
    usage)
      usage_bin="$HOME/.local/bin/orch-usage"
      if [ -x "$usage_bin" ]; then
        usage_line=$(run_usage_line "$usage_bin")
        [ -n "$usage_line" ] && segments+=("$usage_line")
      fi
      ;;
  esac
done

output=""
for segment in ${segments[@]+"${segments[@]}"}; do
  if [ -z "$output" ]; then
    output="$segment"
  else
    output="$output $(printf '\033[2m|\033[0m') $segment"
  fi
done

printf '%s\n' "$output"
