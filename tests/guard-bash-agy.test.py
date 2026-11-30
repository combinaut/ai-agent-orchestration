#!/usr/bin/env python3
"""Verify that the agy hook translates the shared Bash guard's decisions."""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ADAPTER = ROOT / "hooks/guard-bash-agy.py"
GUARD = ROOT / "hooks/guard-bash.py"
PUSH_MAIN = "git push origin main"


def run(script, payload, home):
    return subprocess.run(
        [sys.executable, str(script)],
        input=payload if isinstance(payload, str) else json.dumps(payload),
        text=True,
        capture_output=True,
        env=dict(os.environ, HOME=str(home), ORCH_ENV="none"),
        timeout=30,
    )


def shared_decision(command, cwd, home):
    result = run(
        GUARD,
        {"tool_name": "Bash", "cwd": str(cwd), "tool_input": {"command": command}},
        home,
    )
    assert result.returncode in (0, 2) and not result.stdout, result
    if result.returncode == 2:
        return {"decision": "deny", "reason": result.stderr.strip()}
    assert not result.stderr, result
    return None


def agy_payload(tool, args, cwd=None, **extra):
    payload = {"toolCall": {"name": tool, "args": args}, **extra}
    if cwd is not None:
        payload["cwd"] = str(cwd)
    return payload


def decision(payload, home, adapter=ADAPTER):
    result = run(adapter, payload, home)
    assert result.returncode == 0 and not result.stderr, result
    return json.loads(result.stdout) if result.stdout else None


def test_shared_guard_parity(root, home, repo):
    commands = (
        "gh release list --repo o/r --limit 5",
        "gh run view 1 --json status | jq -r .status",
        "git log --oneline | head",
        "git status > /tmp/status.txt",
        'printf "%s\\n" "$(git branch --show-current)"',
        "(git status && git diff --stat)",
        "bash -c 'git log --oneline | head'",
        "rg -n example docs",
        "python3 scripts/check.py",
        "make test",
        "gh pr merge 1",
        "github-write workflow run ci.yml",
        "git clean -fd",
        "git push upstream feature",
        "heavy-slot take worker-check -- git push origin main",
        PUSH_MAIN,
        "git push origin HEAD:master",
        "git stash",
        "git commit -m 'Generated using Codex'",
    )
    differences = []
    expected_decisions = set()
    for command in commands:
        expected = shared_decision(command, repo, home)
        expected_decisions.add(expected["decision"] if expected else "pass")
        for bypass in (False, True):
            payload = agy_payload(
                "run_command", {"CommandLine": command, "BypassSandbox": bypass}, repo
            )
            actual = decision(payload, home)
            if actual != expected:
                differences.append((command, bypass, expected, actual))
    assert expected_decisions == {"pass", "deny"}, expected_decisions
    assert not differences, differences


def test_working_directory(root, home, repo):
    linked = root / "linked"
    command = "git push origin HEAD"
    assert shared_decision(command, repo, home) is None
    expected = shared_decision(command, linked, home)
    assert expected and expected["decision"] == "deny", expected
    for bypass in (False, True):
        args = {"CommandLine": command, "BypassSandbox": bypass}
        payload = agy_payload("run_command", args, workspacePaths=[str(linked)])
        assert decision(payload, home) == expected
        payload = agy_payload("run_command", args, repo, workspacePaths=[str(linked)])
        assert decision(payload, home) is None
        for requested in (str(linked), "../linked"):
            payload = agy_payload("run_command", {**args, "Cwd": requested}, repo)
            assert decision(payload, home) == expected


def test_task_input_and_unrelated_tools(root, home, repo):
    expected = shared_decision(PUSH_MAIN, repo, home)
    assert expected and expected["decision"] == "deny", expected
    payload = agy_payload(
        "manage_task", {"Action": "send_input", "Input": PUSH_MAIN}, repo
    )
    assert decision(payload, home) == expected
    for tool, args in (
        ("manage_task", {"Action": "status", "Input": PUSH_MAIN}),
        ("view_file", {"CommandLine": PUSH_MAIN}),
    ):
        assert decision(agy_payload(tool, args, repo), home) is None


def test_adapter_errors_fail_open(root, home, repo):
    adapter = root / ADAPTER.name
    adapter.write_text(ADAPTER.read_text())
    (root / GUARD.name).write_text(
        "import sys\nprint('fixture error', file=sys.stderr)\nsys.exit(1)\n"
    )
    for bypass in (False, True):
        payload = agy_payload(
            "run_command", {"CommandLine": PUSH_MAIN, "BypassSandbox": bypass}, repo
        )
        assert decision(payload, home, adapter) is None
    assert decision("invalid JSON", home) is None
    lines = (home / ".claude/hooks/guard-bash.log").read_text().splitlines()
    assert len(lines) == 3, lines
    assert all("guard-bash-agy fail-open" in line for line in lines), lines
    assert "exit 1: fixture error" in lines[0], lines


def setup(root):
    home = root / "home"
    (home / ".claude/hooks").mkdir(parents=True)
    repo = root / "repo"
    repo.mkdir()

    def git(*args):
        subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True)

    git("init", "-q", "-b", "feature")
    git(
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@example.test",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "initial",
    )
    git("worktree", "add", "-q", "-b", "main", str(root / "linked"))
    return home, repo


def main():
    for test in (
        test_shared_guard_parity,
        test_working_directory,
        test_task_input_and_unrelated_tools,
        test_adapter_errors_fail_open,
    ):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            test(root, *setup(root))
            print(f"ok {test.__name__}")


if __name__ == "__main__":
    main()
