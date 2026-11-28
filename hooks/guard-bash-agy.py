#!/usr/bin/env python3
"""agy PreToolUse hook: runs guard-bash.py on a run_command line or on the text
a manage_task send_input types into a running command.
A deny prints {"decision": "deny", "reason": ...}; a pass prints nothing: agy reads
"{}" as a deny. Errors fail open, except on a BypassSandbox run_command.
A BypassSandbox run_command that is not one simple listed command prints
{"decision": "force_ask", ...}; so does any error on that path.
"""

import datetime
import json
import os
import shlex
import subprocess
import sys
from pathlib import Path

GUARD = Path(__file__).resolve().parent / "guard-bash.py"
GUARD_TIMEOUT = 8  # seconds; the agy hook timeout is 10
ORCH_ROOT = Path(__file__).resolve().parents[1]
ORCH_TOOLS = ("orch-signal", "orch-signal-agy", "heavy-slot", "github-write")
# None: any arguments; a dict: the next word must be one of its keys.
# heavy-slot take: the command after -- must itself be listed.
BYPASS_LIST = {
    "orch-signal": None,
    "orch-signal-agy": None,
    "github-write": None,
    "heavy-slot": dict.fromkeys(("count", "list", "stop")),
    "herdr": {
        "pane": dict.fromkeys(
            ("get", "list", "read", "layout", "current", "id", "report-metadata")
        ),
        "workspace": dict.fromkeys(("get", "list", "report-metadata")),
        "tab": dict.fromkeys(("list",)),
        "agent": dict.fromkeys(("list", "get", "read", "wait")),
    },
    "git": dict.fromkeys(("add", "commit", "push")),
    "gh": {
        **dict.fromkeys(("pr", "issue", "api")),
        "run": dict.fromkeys(("list", "view", "watch")),
    },
}
UNQUOTED_STOPS = set(";&|<>()#{}")
HEAVY_SLOT_OPTIONS = ("--wait-max", "--note")
EXPANDING_CHARS = set("$*?[]~")
FORCE_ASK_REASON = (
    "Outside the terminal sandbox, the guard asks for every command except one "
    "simple listed command: orch-signal, orch-signal-agy, github-write, heavy-slot "
    "(take only with a listed command after --), herdr read and report-metadata "
    "subcommands, git add|commit|push, gh pr|issue|api and gh run list|view|watch, "
    "with no redirect, pipe, chain, comment, brace, $( ), $' ', backtick, second line, "
    "-c or -e. Approve this command only if you expect it."
)
GUARD_ERROR_REASON = (
    "The Bash guard could not read or check this command outside the terminal "
    "sandbox; approve it only if you expect it."
)


def log_failure(exc, command=None, kind="fail-open"):
    try:
        line = f"{datetime.datetime.now().astimezone().isoformat(timespec='seconds')} guard-bash-agy {kind}: {type(exc).__name__}: {exc}"
        if isinstance(command, str):
            line += f" command={command[:200]!r}"
        with (Path.home() / ".claude/hooks/guard-bash.log").open("a") as f:
            f.write(line.replace("\n", " ") + "\n")
    except Exception:
        pass


def simple_words(command):
    """Words of one simple command; None when it has an operator or substitution."""
    if "\n" in command or "\r" in command:
        return None
    quote = None
    i = 0
    while i < len(command):
        c = command[i]
        if quote == "'":
            if c == "'":
                quote = None
        elif c == "\\":
            i += 1
        elif c == "`" or command.startswith(("$(", "$'"), i):
            return None
        elif quote == '"':
            if c == '"':
                quote = None
        elif c in "'\"":
            quote = c
        elif c in UNQUOTED_STOPS:
            return None
        i += 1
    return shlex.split(command)


def program_name(word):
    if "/" not in word:
        return word
    name = word.rsplit("/", 1)[1]
    if name not in ORCH_TOOLS or not word.startswith("/"):
        return None
    if any(c in word for c in EXPANDING_CHARS):
        return None
    if os.path.realpath(word) == os.path.realpath(ORCH_ROOT / name):
        return name
    return None


def heavy_slot_child_listed(args):
    """Reads take's name, options and -- in heavy-slot's own order."""
    prefix = args[:1]
    i = 1
    while i < len(args) and args[i] in HEAVY_SLOT_OPTIONS:
        prefix += args[i : i + 2]
        i += 2
    if i >= len(args) or args[i] != "--":
        return False
    if any(c in word for word in prefix for c in EXPANDING_CHARS):
        return False
    child = args[i + 1 :]
    return (
        bool(child) and program_name(child[0]) != "heavy-slot" and listed_words(child)
    )


def listed_words(words):
    if not words or any(w in ("-c", "-e") for w in words[1:]):
        return False
    program = program_name(words[0])
    node = BYPASS_LIST.get(program, False)
    rest = iter(words[1:])
    while node is not None:
        if node is False:
            return False
        word = next(rest, None)
        if program == "heavy-slot" and word == "take":
            return heavy_slot_child_listed(list(rest))
        node = node.get(word, False)
    return True


def bypass_listed(command):
    words = simple_words(command)
    return words is not None and listed_words(words)


def main():
    command = None
    bypass = False
    try:
        data = json.loads(sys.stdin.read())
        call = data["toolCall"]
        run = call.get("name") == "run_command"
        bypass = run
        args = call["args"]
        if run:
            flag = args.get("BypassSandbox")
            bypass = not (flag is None or flag is False)
            command = args["CommandLine"]
        elif call.get("name") == "manage_task" and args.get("Action") == "send_input":
            command = args["Input"]
        else:
            return 0
        cwd = data.get("cwd") or (data.get("workspacePaths") or [None])[0]
        if not isinstance(command, str) or not isinstance(cwd, str):
            raise ValueError("invalid hook input")
        result = subprocess.run(
            [sys.executable, str(GUARD)],
            input=json.dumps(
                {"tool_name": "Bash", "cwd": cwd, "tool_input": {"command": command}}
            ),
            capture_output=True,
            text=True,
            timeout=GUARD_TIMEOUT,
        )
        if result.returncode == 2:
            print(json.dumps({"decision": "deny", "reason": result.stderr.strip()}))
        elif result.returncode != 0:
            raise RuntimeError(f"exit {result.returncode}: {result.stderr.strip()}")
        elif bypass and not bypass_listed(command):
            print(json.dumps({"decision": "force_ask", "reason": FORCE_ASK_REASON}))
    except Exception as exc:
        if bypass:
            log_failure(exc, command, "fail-closed")
            print(json.dumps({"decision": "force_ask", "reason": GUARD_ERROR_REASON}))
        else:
            log_failure(exc, command)
    return 0


if __name__ == "__main__":
    sys.exit(main())
