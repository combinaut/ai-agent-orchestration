#!/usr/bin/env python3
"""Translate agy PreToolUse commands and task input to and from the shared Bash guard."""

import datetime
import json
import subprocess
import sys
from pathlib import Path

GUARD = Path(__file__).resolve().with_name("guard-bash.py")


def log_failure(error):
    try:
        log = Path.home() / ".claude/hooks/guard-bash.log"
        now = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
        detail = f"{type(error).__name__}: {error}".replace("\n", " ")
        with log.open("a") as stream:
            stream.write(f"{now} guard-bash-agy fail-open: {detail}\n")
    except OSError:
        pass


def bash_input(data):
    call = data["toolCall"]
    tool = call["name"]
    args = call.get("args", {})
    if tool == "run_command":
        command = args["CommandLine"]
        requested_cwd = args.get("Cwd")
    elif tool == "manage_task" and args.get("Action") == "send_input":
        command = args["Input"]
        requested_cwd = None
    else:
        return None

    workspaces = data.get("workspacePaths") or []
    cwd = data.get("cwd") or (workspaces[0] if workspaces else None)
    if requested_cwd is not None:
        cwd = str(Path(cwd or ".") / requested_cwd)
    if not isinstance(command, str) or not isinstance(cwd, str):
        raise ValueError("invalid hook input")
    return {"tool_name": "Bash", "cwd": cwd, "tool_input": {"command": command}}


def main():
    try:
        payload = bash_input(json.load(sys.stdin))
        if payload is None:
            return
        result = subprocess.run(
            [sys.executable, str(GUARD)],
            input=json.dumps(payload),
            capture_output=True,
            text=True,
            check=False,
        )
        if result.returncode == 2:
            print(json.dumps({"decision": "deny", "reason": result.stderr.strip()}))
        elif result.returncode != 0:
            raise RuntimeError(f"exit {result.returncode}: {result.stderr.strip()}")
    except Exception as error:
        log_failure(error)


if __name__ == "__main__":
    main()
