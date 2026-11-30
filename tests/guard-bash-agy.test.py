#!/usr/bin/env python3
"""Tests for the agy PreToolUse adapter around guard-bash."""

import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from unittest.mock import patch

os.environ["ORCH_ENV"] = "none"

ROOT = Path(__file__).resolve().parents[1]
ADAPTER = ROOT / "hooks/guard-bash-agy.py"
GUARD = ROOT / "hooks/guard-bash.py"
PUSH_MAIN = "git push origin main"
_spec = importlib.util.spec_from_file_location("guard_bash_agy", ADAPTER)
_adapter = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_adapter)
FORCE_ASK_REASON = _adapter.FORCE_ASK_REASON
GUARD_ERROR_REASON = _adapter.GUARD_ERROR_REASON
SANDBOX_ASK_REASON = _adapter.SANDBOX_ASK_REASON


def git(path, *args):
    subprocess.run(["git", "-C", str(path), *args], check=True, capture_output=True)


def run(payload, home, adapter=ADAPTER):
    env = dict(os.environ, HOME=str(home))
    text = payload if isinstance(payload, str) else json.dumps(payload)
    return subprocess.run(
        [sys.executable, str(adapter)],
        input=text,
        capture_output=True,
        text=True,
        env=env,
        timeout=30,
    )


def agy(command, cwd=None, tool="run_command", args=None, **extra):
    payload = {
        "toolCall": {
            "id": "t1",
            "name": tool,
            "args": args or {"CommandLine": command},
        },
        "stepIdx": 1,
        "hookEventName": "PreToolUse",
        **extra,
    }
    if cwd is not None:
        payload["cwd"] = str(cwd)
    return payload


def guard_reason(command, cwd, home):
    result = subprocess.run(
        [sys.executable, str(GUARD)],
        input=json.dumps(
            {"tool_name": "Bash", "cwd": str(cwd), "tool_input": {"command": command}}
        ),
        capture_output=True,
        text=True,
        env=dict(os.environ, HOME=str(home)),
    )
    assert result.returncode == 2, result
    return result.stderr.strip()


def log_lines(home):
    log = home / ".claude/hooks/guard-bash.log"
    return log.read_text().splitlines() if log.exists() else []


def passed(result):
    return result.returncode == 0 and result.stdout == "" and result.stderr == ""


def denied(result, reason):
    return result.returncode == 0 and json.loads(result.stdout) == {
        "decision": "deny",
        "reason": reason,
    }


def force_asked(result, reason):
    if result.returncode != 0 or result.stderr or not result.stdout:
        return False
    reply = json.loads(result.stdout)
    return reply["decision"] == "force_ask" and reply["reason"] == reason


def bypass(command, cwd, flag=True):
    return agy(None, cwd, args={"CommandLine": command, "BypassSandbox": flag})


LISTED = [
    "orch-signal heartbeat --new-job",
    "orch-signal ask --text 'a > b; c | d && e $(f) `g`'",
    'orch-signal done --summary "ok: a > b"',
    "orch-signal ask --text 'a \" > b'",
    "orch-signal-agy done --outcome succeeded --report /tmp/r.md"
    " --summary 'Verified heavy-slot -- git push origin main is denied'",
    "orch-signal-agy done --outcome succeeded --report /tmp/r.md"
    " --summary 'heavy-slot -- pkill -f vite #'",
    "git commit -m 'fix: deny heavy-slot take a-b -- git push origin main'",
    "orch-signal ask --text a -- git push origin main",
    "orch-signal ask --text heavy-slot git push origin main",
    "git add -- agent heavy-slot",
    "git commit -m 'add files' -- agent heavy-slot",
    "gh issue list --label heavy-slot -- agent",
    "orch-signal ask --text heavy-slot -- git push origin main",
    "git add -- pkill heavy-slot",
    "github-write pr comment 250 --body 'Verified heavy-slot take a-b -- git push origin main'",
    'orch-signal done --summary "ok: \' > b"',
    f"{ROOT}/orch-signal heartbeat",
    f"{ROOT}/orch-signal-agy done --outcome succeeded",
    "heavy-slot take x --note 'a b' -- gh run watch 1",
    "heavy-slot take x --note -- -- gh run watch 1",
    "heavy-slot take x --wait-max 5 --note n -- gh run watch 1",
    "heavy-slot count",
    "heavy-slot list",
    "heavy-slot stop x",
    f"{ROOT}/heavy-slot count",
    f"{ROOT}/github-write pr view 1",
    "github-write pr comment 1 --body hi",
    "github-write --timeout 5 pr view 1",
    "github-write --timeout=5 api repos/o/r",
    "herdr pane list",
    "herdr agent get w1:p1",
    *(f"herdr pane {sub} w1:p1" for sub in ("get", "read", "layout", "current", "id")),
    "herdr pane report-metadata w1:p1 --source s --token a=b",
    "herdr workspace get w1",
    "herdr workspace list",
    "herdr tab list",
    "herdr agent list",
    "herdr agent read w1:p1",
    "herdr agent wait w1:p1",
    "herdr workspace report-metadata w1 --source s --token a=b",
    "git add -A",
    "git commit -m 'fix: a; b'",
    "git push -u origin feature",
    "gh pr view 1 --json url",
    "gh pr list -awendy",
    "gh pr view https://github.com/o/r/pull/1",
    "gh pr list -R o/r",
    "gh pr list --repo github.com/o/r",
    "gh pr list -R=github.com/o/r",
    "gh pr list --repo=github.com/o/r",
    "gh pr list -Rgithub.com/o/r",
    "gh pr list -dRgithub.com/o/r",
    "gh pr list --repo https://github.com/o/r",
    "gh pr list --repo=https://github.com/o/r",
    "gh pr list --repo=git@github.com:o/r",
    "gh issue list --search=https://github.com/o/r",
    "gh issue list",
    "gh api repos/o/r/pulls/1/comments",
    "gh api 'repos/{owner}/{repo}/pulls'",
    "gh run list --branch feature",
    "gh run list -w ci.yml",
    "gh run list -awci.yml",
    "gh run view 1",
    "gh run watch 1",
]
FORCE_ASK = [
    "orch-signal heartbeat > /tmp/new",
    "orch-signal heartbeat >> /tmp/new",
    "orch-signal heartbeat | tee /tmp/new",
    "orch-signal heartbeat; touch /tmp/new",
    "orch-signal heartbeat && touch /tmp/new",
    "orch-signal heartbeat || touch /tmp/new",
    "orch-signal heartbeat & touch /tmp/new",
    "orch-signal heartbeat\ntouch /tmp/new",
    "orch-signal ask --text $(touch /tmp/new)",
    'orch-signal ask --text "$(touch /tmp/new)"',
    "orch-signal ask --text `touch /tmp/new`",
    'orch-signal ask --text "`touch /tmp/new`"',
    "orch-signal ask --file <(touch /tmp/new)",
    "orch-signal ask --file < /tmp/in",
    "(touch /tmp/new)",
    "orch-signal ask --file *(e:'touch /tmp/new':)",
    "herdr pane run p1 -c x",
    'heavy-slot take x -- python3 -c \'open("/tmp/new", "w")\'',
    "heavy-slot take x -- perl -e 'x'",
    "touch /tmp/new",
    "FOO=1 git push",
    "git -C /tmp commit -m x",
    "git",
    "gh repo clone o/r",
    "gh run download 1",
    "gh run",
    "/tmp/orch-signal heartbeat",
    "/tmp/.local/bin/orch-signal-agy heartbeat",
    "/usr/local/bin/git push",
    "~/.local/bin/orch-signal done --outcome succeeded",
    "$HOME/.local/bin/orch-signal heartbeat",
    "'$HOME/.local/bin/orch-signal' heartbeat",
    f"/$HOME/..{ROOT}/orch-signal heartbeat",
    "hooks/../orch-signal heartbeat",
    "herdr pane list #'\ntouch /tmp/new\n#'",
    "herdr pane list # x",
    "orch-signal ask --text $'\\''; touch /tmp/new; echo '",
    'orch-signal ask --text "$\\\n(touch /tmp/new)"',
    "orch-signal ask --text 'a\nb'",
    "orch-signal ask --text a)",
    "orch-signal ask --text a(",
    "orch-signal ask --text a{",
    "orch-signal ask --text a}",
    "orch-signal ask -c x",
    "git commit -e",
    f"{os.path.join('.', os.path.relpath(ROOT / 'orch-signal'))} heartbeat",
    "heavy-slot take x -- touch /tmp/new",
    "heavy-slot take x {--,touch,/tmp/new} -- gh run watch 1",
    "heavy-slot take x -? touch /tmp/new -- gh run watch 1",
    'gh issue list "${(e):-\\$(touch /tmp/new)}"',
    'gh issue list "${x::=96}${(e):-${(#)x}touch /tmp/new${(#)x}}"',
    'orch-signal ask --text "$X"',
    "orch-signal ask --text $X",
    "github-write --timeout $X pr view 1",
    "github-write --timeout n* pr view 1",
    f"{ROOT}/x?/../orch-signal heartbeat",
    "herdr workspace close w1",
    "herdr tab close t1",
    "heavy-slot take x bad gh run watch 1",
    "heavy-slot take x --note n",
    f"{ROOT}/git push",
    "heavy-slot take x --note n? -- gh run watch 1",
    "heavy-slot take x --note n[ -- gh run watch 1",
    "heavy-slot take x --note n] -- gh run watch 1",
    "heavy-slot take x --note ~ -- gh run watch 1",
    "heavy-slot take x $=X -- gh run watch 1",
    "heavy-slot take $=X -- gh run watch 1",
    "heavy-slot take x --note $=X -- gh run watch 1",
    "heavy-slot take x --note n* -- gh run watch 1",
    "heavy-slot take x --note -- gh run watch 1",
    "orch-signal\rx heartbeat",
    "gh api repos/{owner}/{repo}/pulls",
    "heavy-slot take x -- heavy-slot take y -- gh run watch 1",
    "heavy-slot take x --",
    "heavy-slot take x gh run watch 1",
    "herdr pane run w1:p1 'touch /tmp/new'",
    "herdr agent prompt w1:p1 hi",
    "herdr",
    "",
    "orch-signal ask --text a\\;b",
    "orch-signal ask \\",
    'orch-signal ask --text "a\\$b"',
    "heavy-slot",
    "heavy-slot take x --bogus 1 -- gh run watch 1",
    "heavy-slot take a-b '\\--' git push origin main",
    "orch-signal ask --text 'a' > /tmp/new",
    'orch-signal done --summary "a" > /tmp/new',
    "heavy-slot take '$X' -- gh run watch 1",
]
GH_FORCE_ASK = [
    "gh pr list -R other.example/o/r",
    "gh issue list --repo other.example/o/r",
    "gh pr list -R=other.example/o/r",
    "gh issue list --repo=other.example/o/r",
    "gh pr list -Rother.example/o/r",
    "gh pr list -dRother.example/o/r",
    "gh pr list --repo=https://other.example/o/r",
    "gh pr list --repo=git@other.example:o/r",
    "gh pr view https://other.example/o/r/pull/1",
    "gh issue list --search=https://other.example/o/r",
    "gh pr view https://github.com.other.example/o/r/pull/1",
    "gh pr view https://github.com@other.example/o/r/pull/1",
    "gh pr view 1 --web",
    "gh pr view 1 -w",
    "gh pr view 1 --web=true",
    "gh pr view 1 -w=true",
    "gh pr list -dw",
    "gh pr create -fw",
    "heavy-slot take x -- gh run view 1 --web",
]


def test_worker_git(root, home, repo, single):
    for command in (
        "git add -- README.md",
        "git commit -m 'Update README'",
        "git push -u origin HEAD",
        "git push origin HEAD:feature",
    ):
        assert passed(run(bypass(command, repo), home)), command


def test_worker_routine_git(root, home, repo, single):
    commands = (
        "git fetch",
        "git fetch --prune origin",
        "git fetch origin main",
        "git merge --ff-only origin/main",
        "git checkout HEAD -- README.md",
        "git switch feature",
        "git switch -c next origin/main",
        "git status --short",
        "git log -5 --oneline",
        "git diff --stat HEAD",
        "git show HEAD",
        "git rev-parse --show-toplevel",
        "git branch",
        "git branch -a",
        "git branch --list feature",
    )
    blocked = [
        command for command in commands if not passed(run(bypass(command, repo), home))
    ]
    assert not blocked, blocked


def test_worker_routine_git_needs_approval(root, home, repo, single):
    commands = (
        "git fetch --force origin",
        "git fetch origin feature:main",
        "git merge --squash origin/main",
        "git checkout -f feature",
        "git checkout HEAD -- ../README.md",
        "git switch --discard-changes feature",
        "git diff --output=changes.txt",
        "git branch -d feature",
        "git branch -D feature",
        "git branch another",
        "git remote set-url origin elsewhere",
        "git remote add other elsewhere",
    )
    for command in commands:
        assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command
    for command in commands:
        assert force_asked(
            run(bypass(command, repo, False), home), SANDBOX_ASK_REASON
        ), command


def prepare_checkout_paths(repo):
    (repo / "notes").mkdir()
    (repo / "notes/one.txt").write_text("saved\n")
    (repo / "clean.txt").write_text("saved\n")
    git(repo, "add", "notes", "clean.txt")
    git(
        repo,
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-qm",
        "paths",
    )


def test_worker_checkout_clean(root, home, repo, single):
    prepare_checkout_paths(repo)
    (repo / "notes/one.txt").write_text("local work\n")
    for flag in (True, False):
        assert passed(run(bypass("git checkout HEAD -- clean.txt", repo, flag), home))


def test_worker_checkout_unstaged(root, home, repo, single):
    prepare_checkout_paths(repo)
    (repo / "notes/one.txt").write_text("local work\n")
    for flag, reason in ((True, FORCE_ASK_REASON), (False, SANDBOX_ASK_REASON)):
        command = "git checkout HEAD -- notes/one.txt"
        assert force_asked(run(bypass(command, repo, flag), home), reason), command


def test_worker_checkout_staged_directory(root, home, repo, single):
    prepare_checkout_paths(repo)
    (repo / "notes/one.txt").write_text("local work\n")
    git(repo, "add", "notes/one.txt")
    for flag, reason in ((True, FORCE_ASK_REASON), (False, SANDBOX_ASK_REASON)):
        command = "git checkout HEAD -- clean.txt notes"
        assert force_asked(run(bypass(command, repo, flag), home), reason), command


def test_worker_checkout_assume_unchanged(root, home, repo, single):
    prepare_checkout_paths(repo)
    git(repo, "update-index", "--assume-unchanged", "notes/one.txt")
    (repo / "notes/one.txt").write_text("local work\n")
    command = "git checkout HEAD -- notes"
    for flag, reason in ((True, FORCE_ASK_REASON), (False, SANDBOX_ASK_REASON)):
        assert force_asked(run(bypass(command, repo, flag), home), reason), command


def test_worker_checkout_status_failure(root, home, repo, single):
    command = "git checkout HEAD -- clean.txt"
    for flag, reason in ((True, FORCE_ASK_REASON), (False, SANDBOX_ASK_REASON)):
        assert force_asked(run(bypass(command, root, flag), home), reason), command


def test_worker_push_other_remote_in_sandbox(root, home, repo, single):
    track_origin(repo)
    git(repo, "remote", "add", "upstream", "../upstream.git")
    command = "git push upstream feature"
    assert force_asked(run(bypass(command, repo, False), home), SANDBOX_ASK_REASON)
    assert passed(run(bypass("git push origin feature", repo, False), home))


def test_worker_bare_push_without_default_in_sandbox(root, home, repo, single):
    track_origin(repo)
    assert passed(run(bypass("git push", repo, False), home))
    git(repo, "symbolic-ref", "--delete", "refs/remotes/origin/HEAD")
    git(repo, "update-ref", "refs/remotes/origin/master", "HEAD")
    assert force_asked(run(bypass("git push", repo, False), home), SANDBOX_ASK_REASON)


def test_worker_branch_listing_forms(root, home, repo, single):
    blocked = [
        (command, flag)
        for command in (
            "git branch -avv",
            "git branch --contains HEAD",
            "git branch --contains",
        )
        for flag in (True, False)
        if not passed(run(bypass(command, repo, flag), home))
    ]
    assert not blocked, blocked


def test_worker_sandbox_git_redirect(root, home, repo, single):
    command = "git branch --show-current"
    assert passed(run(bypass(command, repo, False), home))
    assert passed(run(bypass(command + " 2>/dev/null", repo, False), home))
    assert force_asked(
        run(
            bypass(command + " 2>&1; git branch -D feature 2>/dev/null", repo, False),
            home,
        ),
        SANDBOX_ASK_REASON,
    )
    assert force_asked(
        run(bypass("git push origin feature '2'>/dev/null", repo, False), home),
        SANDBOX_ASK_REASON,
    )


def test_worker_explicit_push_without_origin_head(root, home, repo, single):
    track_origin(repo)
    git(repo, "symbolic-ref", "--delete", "refs/remotes/origin/HEAD")
    git(repo, "update-ref", "refs/remotes/origin/main", "HEAD")
    commands = (
        "git push origin feature",
        "git push -u origin feature",
        "git push origin HEAD",
    )
    blocked = [
        command for command in commands if not passed(run(bypass(command, repo), home))
    ]
    assert not blocked, blocked
    assert force_asked(run(bypass("git push", repo), home), FORCE_ASK_REASON)
    for branch in ("main", "master"):
        command = f"git push origin {branch}"
        assert denied(
            run(bypass(command, repo), home), guard_reason(command, repo, home)
        )
        git(repo, "branch", "-m", branch)
        command = "git push origin HEAD"
        assert denied(
            run(bypass(command, repo), home), guard_reason(command, repo, home)
        )


def test_worker_git_dash_path(root, home, repo, single):
    (repo / "-example").touch()
    assert passed(run(bypass("git add -- -example", repo), home))


def test_worker_git_needs_approval(root, home, repo, single):
    for command in (
        "git push --force origin feature",
        "git push -f origin feature",
        "git push origin +feature",
        "git push origin feature:other",
        "git push origin other",
        "git push origin --delete feature",
        "git add --pathspec-from-file=/tmp/list",
        "git commit -F /tmp/message",
    ):
        assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command


def test_worker_push_config(root, home, repo, single):
    command = "git push origin HEAD"
    git(repo, "symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/feature")
    assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command
    git(repo, "symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/trunk")
    for key, value in (
        ("remote.origin.mirror", "true"),
        ("remote.origin.push", "refs/heads/feature:refs/heads/main"),
        ("remote.origin.push", "refs/heads/feature:refs/heads/feature"),
        ("push.recurseSubmodules", "on-demand"),
        ("push.followTags", "true"),
    ):
        git(repo, "config", key, value)
        assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), key
        assert force_asked(
            run(bypass(command, repo, False), home), SANDBOX_ASK_REASON
        ), key
        git(repo, "config", "--unset", key)


def test_worker_push_unknown_default(root, home, repo, single):
    command = "git push origin HEAD"
    git(repo, "symbolic-ref", "--delete", "refs/remotes/origin/HEAD")
    assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), (
        "missing origin/HEAD"
    )
    git(repo, "symbolic-ref", "refs/remotes/origin/HEAD", "refs/heads/trunk")
    assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), (
        "invalid origin/HEAD"
    )


def track_origin(repo):
    git(repo, "config", "remote.origin.url", "../origin.git")
    git(repo, "config", "remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*")
    git(repo, "config", "branch.feature.remote", "origin")
    git(repo, "config", "branch.feature.merge", "refs/heads/feature")
    git(repo, "update-ref", "refs/remotes/origin/feature", "HEAD")
    git(repo, "update-ref", "refs/remotes/origin/trunk", "HEAD")


def test_worker_bare_push(root, home, repo, single):
    track_origin(repo)
    result = run(bypass("git push", repo), home)
    assert passed(result), result.stdout

    git(repo, "config", "remote.origin.pushurl", "../origin.git")
    for mode in ("simple", "current", "upstream"):
        git(repo, "config", "push.default", mode)
        assert passed(run(bypass("git push", repo), home)), mode

    git(repo, "config", "remote.pushDefault", "origin")
    git(repo, "config", "push.recurseSubmodules", "no")
    assert passed(run(bypass("git push", repo), home))
    git(repo, "config", "branch.feature.pushRemote", "origin")
    assert passed(run(bypass("git push", repo), home))


def test_worker_bare_push_inherited_recursion(root, home, repo, single):
    track_origin(repo)
    git(repo, "config", "submodule.recurse", "true")
    result = run(bypass("git push", repo), home)
    assert force_asked(result, FORCE_ASK_REASON), result

    git(repo, "config", "push.recurseSubmodules", "no")
    assert passed(run(bypass("git push", repo), home))
    git(repo, "config", "push.recurseSubmodules", "check")
    assert force_asked(run(bypass("git push", repo), home), FORCE_ASK_REASON)

    git(repo, "config", "push.recurseSubmodules", "no")
    git(repo, "config", "--remove-section", "submodule")
    git(repo, "config", "submodule.recurse", "true")
    assert force_asked(run(bypass("git push", repo), home), FORCE_ASK_REASON)
    git(repo, "config", "push.recurseSubmodules", "on-demand")
    git(repo, "config", "submodule.recurse", "false")
    assert passed(run(bypass("git push", repo), home))


def test_worker_bare_push_missing_upstream(root, home, repo, single):
    track_origin(repo)
    git(repo, "update-ref", "-d", "refs/remotes/origin/feature")
    result = run(bypass("git push", repo), home)
    assert force_asked(result, FORCE_ASK_REASON), result


def test_worker_bare_push_dangling_default(root, home, repo, single):
    track_origin(repo)
    git(repo, "update-ref", "-d", "refs/remotes/origin/trunk")
    result = run(bypass("git push", repo), home)
    assert force_asked(result, FORCE_ASK_REASON), result


def test_worker_bare_push_config(root, home, repo, single):
    track_origin(repo)
    git(repo, "config", "push.default", "matching")
    assert denied(
        run(bypass("git push", repo), home), guard_reason("git push", repo, home)
    )
    git(repo, "config", "--unset", "push.default")

    for key, value, original in (
        ("branch.feature.remote", "other", "origin"),
        ("branch.feature.merge", "refs/heads/other", "refs/heads/feature"),
        ("push.default", "nothing", None),
        ("remote.origin.pushurl", "../other.git", None),
        ("remote.origin.pushurl", " ../origin.git", None),
        ("remote.origin.pushurl", "", None),
        ("remote.origin.mirror", "true", None),
        ("push.recurseSubmodules", "on-demand", None),
        ("push.followTags", "true", None),
        ("branch.feature.pushRemote", "other", None),
        ("remote.pushDefault", "other", None),
        ("remote.origin.push", "refs/heads/feature:refs/heads/other", None),
        ("url.../other.git.pushInsteadOf", "../origin.git", None),
    ):
        git(repo, "config", key, value)
        result = run(bypass("git push", repo), home)
        assert force_asked(result, FORCE_ASK_REASON), (key, value, result)
        if original is None:
            git(repo, "config", "--unset", key)
        else:
            git(repo, "config", key, original)

    for key, added, matching in (
        ("branch.feature.merge", "refs/heads/other", "refs/heads/feature"),
        ("remote.origin.pushurl", "../other.git", "../origin.git"),
        ("remote.origin.url", "../other.git", "../origin.git"),
    ):
        git(repo, "config", "--add", key, added)
        git(repo, "config", "--add", key, matching)
        assert force_asked(run(bypass("git push", repo), home), FORCE_ASK_REASON), key
        git(repo, "config", "--unset-all", key)
        track_origin(repo)


def test_worker_bare_push_branches(root, home, repo, single):
    track_origin(repo)
    for command in ("git push -u", "git push --set-upstream", "git push origin"):
        assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command

    git(repo, "symbolic-ref", "--delete", "refs/remotes/origin/HEAD")
    assert force_asked(run(bypass("git push", repo), home), FORCE_ASK_REASON)
    git(repo, "symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/feature")
    assert force_asked(run(bypass("git push", repo), home), FORCE_ASK_REASON)
    git(repo, "symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/trunk")
    for branch in ("main", "master"):
        git(repo, "branch", "-m", branch)
        git(repo, "config", f"branch.{branch}.merge", f"refs/heads/{branch}")
        assert denied(
            run(bypass("git push", repo), home), guard_reason("git push", repo, home)
        )
    git(repo, "checkout", "--detach", "-q")
    assert force_asked(run(bypass("git push", repo), home), FORCE_ASK_REASON)


def test_worker_github(root, home, repo, single):
    bin_dir = home / ".local/bin"
    bin_dir.mkdir(parents=True)
    github_write = bin_dir / "github-write"
    github_write.symlink_to(ROOT / "github-write")
    mutation = (
        "api graphql -f 'query=mutation { resolveReviewThread(input: "
        '{threadId: "thread"}) { thread { isResolved } } }\''
    )
    for command in (
        "github-write --timeout 60 pr create --head feature --draft --title Title --body Text",
        "github-write pr edit 1 --add-label testing",
        "github-write api repos/o/r/pulls/1/comments/2/replies -f body=Text",
        f"{github_write} --timeout 60 api repos/o/r/pulls/1/comments/2/replies -f body=Text",
        "github-write pr comment 1 --body 'Docs at https://example.org/'",
        f"github-write {mutation}",
        f"{github_write} --timeout 60 {mutation}",
        """github-write api graphql -f 'query=mutation { addComment(input: {body: "See mergePullRequest(example)"}) { clientMutationId } }'""",
        "github-write pr ready 1",
        "github-write pr review 1 --comment -e",
        "github-write pr comment 1 --body 'line one\nline two \\ literal'",
        "github-write pr comment 1 --body 'literal $(text) | > ;'",
        "github-write pr comment 1 --body escaped\\ value",
        "github-write api repos/o/r/pulls/1 -XPATCH -f title=Updated",
        "github-write pr comment 1 --body-file /tmp/outside",
        "github-write pr create --draft --title Title --body Text",
        "github-write pr edit 1 --repo=other.example/o/r --add-label testing",
        "github-write --timeout 5 repo clone o/r",
        "github-write --timeout=5 run download 1",
        "github-write",
    ):
        for flag in (True, False):
            assert passed(run(bypass(command, repo, flag), home)), command


def test_worker_heavy_slot_checks_child(root, home, repo, single):
    for child in (
        "git switch -c next origin/main",
        "heavy-slot count",
        "github-write api graphql -f 'query=mutation { example { result } }'",
        "github-write pr review 1 --comment -e",
        "github-write pr comment 1 --body 'line one\nline two'",
    ):
        command = f"heavy-slot take x --note 'why?' -- {child}"
        assert passed(run(bypass(command, repo), home)), command


def test_worker_unrecognized_heavy_slot_take(root, home, repo, single):
    child = "git branch --merged HEAD"
    for flag, reason in ((False, SANDBOX_ASK_REASON), (True, FORCE_ASK_REASON)):
        assert force_asked(run(bypass(child, repo, flag), home), reason), child
        for prefix in (
            "./heavy-slot take worker-test --",
            "heavy-slot take worker-test --bogus --",
        ):
            command = f"{prefix} {child}"
            assert force_asked(run(bypass(command, repo, flag), home), reason), command
        assert passed(
            run(bypass("heavy-slot take worker-test -- git status", repo, flag), home)
        )


def test_worker_heavy_slot_preserves_child_denial(root, home, repo, single):
    for flag in (False, True):
        direct = run(bypass(PUSH_MAIN, repo, flag), home)
        assert denied(direct, guard_reason(PUSH_MAIN, repo, home))
        for prefix in (
            "heavy-slot take worker-test --",
            f"{ROOT}/heavy-slot take worker-test --note -- --",
        ):
            command = f"{prefix} {PUSH_MAIN}"
            wrapped = run(bypass(command, repo, flag), home)
            assert (
                wrapped.returncode == direct.returncode
                and wrapped.stdout == direct.stdout
            )


def test_worker_nested_heavy_slot_asks(root, home, repo, single):
    child = "heavy-slot take worker-inner -- git status"
    for flag, reason in ((False, SANDBOX_ASK_REASON), (True, FORCE_ASK_REASON)):
        assert passed(run(bypass(child, repo, flag), home)), child
        command = f"heavy-slot take worker-outer -- {child}"
        assert force_asked(run(bypass(command, repo, flag), home), reason), command
        command = f"heavy-slot take worker-outer -- mise exec -- {child}"
        assert force_asked(run(bypass(command, repo, flag), home), reason), command


def test_worker_github_protected_writes_ask(root, home, repo, single):
    commands = (
        "github-write pr merge 1 --squash",
        "github-write --timeout=60 workflow run deploy.yml",
        "github-write run rerun 1",
        "github-write api repos/o/r/actions/workflows/deploy.yml/dispatches -f ref=feature",
        "github-write api repos/o/r/pulls/1 -X PATCH -f state=closed",
        "github-write api -XPUT repos/o/r/pulls/1/merge",
        "github-write api graphql -f 'query=mutation { mergePullRequest(input: {}) { clientMutationId } }'",
        "github-write api graphql -f 'query=mutation { mergePullRequest, (input: {}) { clientMutationId } }'",
        "github-write api graphql --input query.json",
    )
    accepted = [
        (command, flag)
        for command in commands
        for flag, reason in ((False, SANDBOX_ASK_REASON), (True, FORCE_ASK_REASON))
        if not force_asked(run(bypass(command, repo, flag), home), reason)
    ]
    assert not accepted, accepted


def test_worker_github_repo_scoped_operations(root, home, repo, single):
    operations = (
        ("pr merge 1", "pr -R o/r merge 1"),
        ("workflow run deploy.yml", "workflow --repo=o/r run deploy.yml"),
        ("workflow run deploy.yml", "workflow run -R o/r deploy.yml"),
        ("run rerun 1", "run -Ro/r rerun 1"),
    )
    unexpected = []
    for launcher in ("gh", "github-write"):
        pairs = operations
        if launcher == "gh":
            pairs += (("pr merge 1", "-R o/r pr merge 1"),)
        for flag, reason in ((True, FORCE_ASK_REASON), (False, SANDBOX_ASK_REASON)):
            for pair in pairs:
                for operation in pair:
                    command = f"{launcher} {operation}"
                    if not force_asked(run(bypass(command, repo, flag), home), reason):
                        unexpected.append((command, flag))
            command = "github-write pr -R o/r ready 1"
            assert passed(run(bypass(command, repo, flag), home)), command
    assert not unexpected, unexpected


def test_worker_github_api_grouped_method(root, home, repo, single):
    endpoint = "repos/o/r/dispatches"
    unexpected = []
    for flag, reason in ((True, FORCE_ASK_REASON), (False, SANDBOX_ASK_REASON)):
        for options in (
            "-i -X POST",
            "-iXPOST",
            "-iX POST",
            "-iX=POST",
            "-iX",
            "-i=XPOST",
            "--method=",
            "--unknown",
        ):
            command = f"github-write api {endpoint} {options}"
            if not force_asked(run(bypass(command, repo, flag), home), reason):
                unexpected.append((command, flag))
        for options in ("-i -X GET", "-iXGET", "-iX GET"):
            command = f"github-write api rate_limit {options}"
            assert passed(run(bypass(command, repo, flag), home)), command
    assert not unexpected, unexpected


def test_worker_github_graphql_branch_merge(root, home, repo, single):
    for flag, reason in ((True, FORCE_ASK_REASON), (False, SANDBOX_ASK_REASON)):
        for operation in ("resolveReviewThread", "unresolveReviewThread"):
            command = f"github-write api graphql -f 'query=mutation {{ {operation}(input: {{}}) {{ clientMutationId }} }}'"
            assert passed(run(bypass(command, repo, flag), home)), command
        command = "github-write api graphql -f 'query=mutation { mergeBranch(input: {}) { clientMutationId } }'"
        assert force_asked(run(bypass(command, repo, flag), home), reason), command


def test_worker_github_line_continuation(root, home, repo, single):
    unexpected = []
    for flag, reason in ((True, FORCE_ASK_REASON), (False, SANDBOX_ASK_REASON)):
        for command in (
            "github-write pr mer\\" + "\n" + "ge 1",
            "github-write pr com\\" + "\n" + "ment 1 --body text",
            'github-write pr "mer\\' + "\n" + 'ge" 1',
        ):
            if not force_asked(run(bypass(command, repo, flag), home), reason):
                unexpected.append((command, flag))
        for command in (
            "github-write pr comment 1 --body 'line one\nline two'",
            'github-write pr "com\\' + "\n" + 'ment" 1 --body text',
        ):
            assert passed(run(bypass(command, repo, flag), home)), command
    assert not unexpected, unexpected


def test_worker_sandbox_child_error_reason(root, home, repo, single):
    adapter = fake_adapter(
        root,
        "import json, sys\n"
        "command = json.load(sys.stdin)['tool_input']['command']\n"
        "if command.strip() == 'git status': raise OSError('fixture child check failed')\n",
    )
    payload = bypass("heavy-slot take worker-test -- git status", repo, False)
    reason = "The Bash guard could not check the heavy-slot child in the terminal sandbox. Approve it only if you expect it."
    assert force_asked(run(payload, home, adapter=adapter), reason)
    assert any("fail-closed" in line for line in log_lines(home))


def test_worker_graphql_query(root, home, repo, single):
    for command in (
        "gh api graphql -f 'query=query { viewer { login } }'",
        "gh api graphql --raw-field 'query={ viewer { login } }'",
    ):
        assert passed(run(bypass(command, repo), home)), command


def test_worker_graphql_needs_approval(root, home, repo, single):
    for command in (
        "gh api graphql -f 'query=mutation { addComment(input: {}) { clientMutationId } }'",
        "gh api graphql -f 'query=query { viewer { login } } # MuTaTiOn'",
        "gh api graphql -F query=@query.graphql",
        "gh api graphql --input query.json",
        "gh api graphql -f 'query={ viewer { login } }' --input query.json",
        'gh api graphql -f "query=$QUERY"',
    ):
        assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command


def test_worker_github_needs_approval(root, home, repo, single):
    (root / "github-write").symlink_to(ROOT / "github-write")
    for command in (
        "github-write pr comment 1 --body hi; echo done",
        "github-write pr comment 1 --body hi | cat",
        "github-write pr comment 1 --body hi > /tmp/out",
        "github-write pr comment 1 --body $(printf hi)",
        'github-write pr comment 1 --body "$(printf hi)"',
        "heavy-slot take x -- github-write pr comment 1 --body hi && echo done",
        f"{root}/github-write pr view 1",
    ):
        assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command


def docker_env(home):
    bin_dir = home / "bin"
    bin_dir.mkdir()
    docker = bin_dir / "docker"
    docker.write_text("#!/bin/sh\nprintf '%s\\n' unix:///var/run/docker.sock\n")
    docker.chmod(0o755)
    env = dict(os.environ)
    for key in (
        "DOCKER_HOST",
        "DOCKER_CONTEXT",
        "DOCKER_CONFIG",
        "BUILDX_CONFIG",
        "BUILDX_BUILDER",
    ):
        env.pop(key, None)
    env["PATH"] = f"{bin_dir}{os.pathsep}{env['PATH']}"
    return patch.dict(os.environ, env, clear=True)


def test_worker_docker(root, home, repo, single):
    with docker_env(home):
        assert_worker_docker(home, repo)


def assert_worker_docker(home, repo):
    for command in (
        "docker build -t smoke .",
        "docker buildx build .",
        "docker run --rm smoke",
    ):
        assert passed(run(bypass(command, repo), home)), command

    docker_config = home / ".docker/buildx"
    docker_config.mkdir(parents=True)
    (docker_config / "current").write_text('{"Name":"remote"}')
    command = "docker buildx build ."
    assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command
    (docker_config / "current").unlink()
    (docker_config / "defaults").mkdir()
    (docker_config / "defaults/configured").write_text("remote")
    assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command

    docker = home / "bin/docker"
    docker.write_text("#!/bin/sh\nprintf '%s\\n' tcp://remote:2376\n")
    command = "docker run --rm smoke"
    assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command


def test_worker_docker_needs_approval(root, home, repo, single):
    (repo / "https:/example.org/repo.git").mkdir(parents=True)
    with docker_env(home):
        for command in (
            "docker build /tmp",
            "docker build https://example.org/repo.git",
            "docker buildx build --push .",
            "docker run --privileged smoke",
            "docker run -v /tmp:/host smoke",
            "docker run --mount type=bind,source=/tmp,target=/host smoke",
        ):
            assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), (
                command
            )


def test_worker_sandbox(root, home, repo, single):
    for command in (
        "rspec spec/example_spec.rb",
        "bundle exec rspec",
        "bats test.bats",
        "vitest run",
        "yarn test",
        "npm test",
        "pytest",
        "python -m pytest",
        "python3 -m unittest",
        "heavy-slot take worker-tests -- bats test.bats",
        "mise exec -- bats test.bats",
    ):
        assert passed(run(bypass(command, repo, False), home)), command
        assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command
    for command in (
        "kamal deploy",
        "./scripts/deploy-staging",
        "mise exec -- ./scripts/deploy-production",
        "git clean -fd",
        "git reset --hard",
        "gh pr merge 1 -sR other.example/o/r",
        "bats test.bats && ./scripts/deploy-staging",
        "bash ./scripts/deploy-staging",
        "npm run deploy:production",
        "git push --force-with-lease origin feature",
    ):
        assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command
        assert force_asked(
            run(bypass(command, repo, False), home), SANDBOX_ASK_REASON
        ), command
    for command in ("mise trust", "touch /tmp/outside"):
        assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command


def test_worker_sandbox_comment(root, home, repo, single):
    command = "printf '%s' ok # example; git clean -fd"
    assert passed(run(bypass(command, repo, False), home)), command
    command = "printf '%s' ok # comment\ngit clean -fd"
    assert force_asked(run(bypass(command, repo, False), home), SANDBOX_ASK_REASON)


def test_worker_deploy_plan_test(root, home, repo, single):
    command = "heavy-slot take worker-tests -- mise run ci:deploy-plan:test"
    assert passed(run(bypass(command, repo, False), home)), command
    assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command
    for task in (
        "deploy:test",
        "deploy:staging",
        "deploy-staging:test",
        "release:test",
        "kamal:test",
    ):
        command = f"mise run {task}"
        assert force_asked(
            run(bypass(command, repo, False), home), SANDBOX_ASK_REASON
        ), command


def test_bypass_listed(root, home, repo, single):
    bin_dir = home / ".local/bin"
    bin_dir.mkdir(parents=True)
    (bin_dir / "orch-signal-agy").symlink_to(ROOT / "orch-signal-agy")
    wrapper = f"{bin_dir}/orch-signal-agy heartbeat --new-job"
    prose = f"{bin_dir}/orch-signal-agy done --summary 'heavy-slot -- {PUSH_MAIN}'"
    for command in [*LISTED, wrapper, prose]:
        assert passed(run(bypass(command, repo), home)), command


def test_bypass_force_ask(root, home, repo, single):
    for command in [*FORCE_ASK, *GH_FORCE_ASK]:
        result = run(bypass(command, repo), home)
        assert force_asked(result, FORCE_ASK_REASON), (
            command,
            result,
        )
    (root / "\\`x\\`").symlink_to(ROOT)
    command = f'"{root}/\\`x\\`/orch-signal" heartbeat'
    assert force_asked(run(bypass(command, repo), home), FORCE_ASK_REASON), command
    fake_bin = root / "fakehome/.local/bin"
    fake_bin.mkdir(parents=True)
    (fake_bin / "orch-signal-agy").symlink_to(ROOT / "orch-signal-agy")
    (root / "hop").symlink_to(ROOT / "heavy-slot")
    (root / "heavy-slot").symlink_to(root / "hop")
    (home / ".local/bin").mkdir(parents=True)
    (home / ".local/bin/orch-signal").symlink_to(root / "hop")
    for command in (
        f"{fake_bin}/orch-signal-agy heartbeat",
        f"{root}/heavy-slot count",
        f"{home}/.local/bin/orch-signal heartbeat",
    ):
        result = run(bypass(command, repo), home)
        assert force_asked(result, FORCE_ASK_REASON), (command, result)


def test_heavy_slot_child(root, home, repo, single):
    child = _adapter.heavy_slot_child
    assert child(["heavy-slot", "take", "x", "--", "gh", "run", "list"]) == [
        "gh",
        "run",
        "list",
    ]
    assert child(["heavy-slot"]) is None
    assert child(["orch-signal", "take", "x", "--", "gh", "run", "list"]) is None
    assert child(["heavy-slot", "stop", "x", "--", "gh", "run", "list"]) is None


def test_shell_words(root, home, repo, single):
    words = _adapter.shell_words
    assert words("a 'b c'--<x") == [
        ("a", 1, True),
        ("b c--", 9, False),
        ("x", 11, False),
    ]
    assert words('"it\'s" b') == [("it's", 6, True), ("b", 8, False)]
    assert words("a '' b") == [("a", 1, True), ("", 4, False), ("b", 6, False)]
    assert words("a\\") == [("a\\", 2, True)]
    assert [(w, f) for w, _, f in words("a;b&c|d>e(f)g\nh")] == [
        ("a", True),
        ("b", True),
        ("c", True),
        ("d", True),
        ("e", False),
        ("f", True),
        ("g", True),
        ("h", True),
    ]


def test_bypass_deny_wins(root, home, repo, single):
    for command in (PUSH_MAIN, PUSH_MAIN + " > /tmp/new"):
        result = run(bypass(command, repo), home)
        assert denied(result, guard_reason(command, repo, home)), result
    for command in (
        "heavy-slot take a-b -- " + PUSH_MAIN,
        "heavy-slot take a-b --note n -- " + PUSH_MAIN,
        "heavy-slot take a-b -- " + PUSH_MAIN + " > /tmp/new",
        "heavy-slot take a-b --note 'why?' -- " + PUSH_MAIN,
        "heavy-slot take a-b -- " + PUSH_MAIN + ' "$X"',
        "heavy-slot take a-b -- heavy-slot take c-d -- " + PUSH_MAIN,
    ):
        child = command.rsplit(" -- ", 1)[1]
        result = run(bypass(command, repo), home)
        assert denied(result, guard_reason(child, repo, home)), (command, result)
    for prefix in (
        "heavy-slot take a-b --note -- -- ",
        "heavy-slot take a-b '--' ",
        "heavy''-slot take a-b -- ",
    ):
        result = run(bypass(prefix + PUSH_MAIN, repo), home)
        assert denied(result, guard_reason(PUSH_MAIN, repo, home)), (prefix, result)
    redirect = PUSH_MAIN + " > /tmp/new"
    for command, child in (
        ("heavy-slot take a-b --note -- -- " + redirect, redirect),
        ("heavy-slot take 'a?b' --note -- -- " + PUSH_MAIN, PUSH_MAIN),
        ("heavy-slot take a-b --bogus 1 --note -- -- " + PUSH_MAIN, PUSH_MAIN),
        ("heavy-slot take a-b --</dev/null " + PUSH_MAIN, "</dev/null " + PUSH_MAIN),
        ("heavy-slot take a-b '--' " + redirect, redirect),
        ("heavy''-slot take a-b -- " + redirect, redirect),
        (f"{ROOT}/heavy-slot take a-b -- " + redirect, redirect),
        ("heavy-slot take a-b \\-- " + redirect, redirect),
    ):
        result = run(bypass(command, repo), home)
        assert denied(result, guard_reason(child, repo, home)), (command, result)


def test_bypass_fail_closed(root, home, repo, single):
    for command in ("orch-signal ask --text 'open",):
        assert force_asked(run(bypass(command, repo), home), GUARD_ERROR_REASON)
    for payload in (
        bypass("orch-signal heartbeat", None),
        agy(None, repo, args={"BypassSandbox": True}),
        agy(None, repo, args=["CommandLine"]),
    ):
        assert force_asked(run(payload, home), GUARD_ERROR_REASON), payload
    for flag in ("yes", 1, [True], 0):
        result = run(bypass("gh run list", repo, flag), home)
        assert force_asked(result, GUARD_ERROR_REASON), (flag, result)
    assert denied(
        run(bypass(PUSH_MAIN, repo, "yes"), home), guard_reason(PUSH_MAIN, repo, home)
    )
    crash = fake_adapter(root, "import sys\nsys.exit(1)\n")
    result = run(bypass("orch-signal heartbeat", repo), home, adapter=crash)
    assert force_asked(result, GUARD_ERROR_REASON), result
    assert all(" guard-bash-agy fail-closed: " in line for line in log_lines(home))
    assert len(log_lines(home)) == 9


def test_sandboxed_untouched(root, home, repo, single):
    for command in [*FORCE_ASK[:3], *GH_FORCE_ASK]:
        assert passed(run(agy(command, repo), home)), command
        assert passed(run(bypass(command, repo, False), home)), command
        assert passed(run(bypass(command, repo, None), home)), command
    assert denied(
        run(bypass(PUSH_MAIN, repo, False), home), guard_reason(PUSH_MAIN, repo, home)
    )


def fake_adapter(root, guard_body):
    hooks = root / "fake-hooks"
    hooks.mkdir()
    (hooks / "guard-bash-agy.py").write_text(ADAPTER.read_text())
    (hooks / "guard-bash.py").write_text(guard_body)
    return hooks / "guard-bash-agy.py"


def setup(root):
    home = root / "home"
    (home / ".claude/hooks").mkdir(parents=True)
    repo = root / "repo"
    repo.mkdir()
    git(repo, "init", "-q", "-b", "feature")
    git(
        repo,
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "init",
    )
    git(repo, "worktree", "add", "-q", str(root / "linked"), "-b", "other")
    git(repo, "symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/trunk")
    single = root / "single"
    single.mkdir()
    git(single, "init", "-q")
    return home, repo, single


def test_deny(root, home, repo, single):
    result = run(agy(PUSH_MAIN, repo), home)
    assert denied(result, guard_reason(PUSH_MAIN, repo, home)), result


def test_cwd(root, home, repo, single):
    assert "decision" in json.loads(run(agy("git stash", repo), home).stdout)
    assert passed(run(agy("git stash", single, workspacePaths=[str(repo)]), home))


def test_workspace_path(root, home, repo, single):
    result = run(agy("git stash", workspacePaths=[str(repo)]), home)
    assert "decision" in json.loads(result.stdout), result


def test_command_cwd_protected_branches(root, home, repo, single):
    command = "git push -u origin HEAD"
    observed = {}
    for branch in ("main", "trunk"):
        checkout = root / branch
        git(repo, "worktree", "add", "-q", "-b", branch, str(checkout))
        payload = bypass(command, repo)
        payload["toolCall"]["args"]["Cwd"] = str(checkout)
        result = run(payload, home)
        observed[branch] = json.loads(result.stdout) if result.stdout else {}
    assert observed["main"].get("decision") == "deny", observed
    assert observed["trunk"].get("decision") == "force_ask", observed
    assert observed["trunk"].get("reason") == FORCE_ASK_REASON, observed


def test_command_cwd_workspace_scope(root, home, repo, single):
    alias = root / "checkout-link"
    alias.symlink_to(repo, target_is_directory=True)
    payload = bypass("git push origin HEAD", repo)
    payload["toolCall"]["args"]["Cwd"] = str(alias)
    assert passed(run(payload, home))
    payload["workspacePaths"] = [str(single)]
    result = run(payload, home)
    assert result.stdout and json.loads(result.stdout)["decision"] == "force_ask"
    payload["workspacePaths"] = [str(repo)]
    del payload["cwd"]
    assert passed(run(payload, home))
    payload["toolCall"]["args"].update(BypassSandbox=False, Cwd="relative")
    result = run(payload, home)
    assert result.stdout and json.loads(result.stdout)["decision"] == "force_ask"


def test_command_cwd_subfolder(root, home, repo, single):
    subfolder = repo / "app"
    subfolder.mkdir()
    cases = (("git status", False), ("npm test", False), ("git push origin HEAD", True))
    results = {}
    for command, outside_sandbox in cases:
        payload = bypass(command, repo, outside_sandbox)
        payload["workspacePaths"] = [str(repo)]
        payload["toolCall"]["args"]["Cwd"] = str(subfolder)
        results[command] = passed(run(payload, home))
    assert all(results.values()), results


def test_command_cwd_other_checkouts(root, home, repo, single):
    nested = repo / "nested"
    git(repo, "worktree", "add", "-q", "-b", "nested-feature", str(nested))
    for path in (root / "linked", repo / ".." / "linked", nested):
        payload = bypass("git push origin HEAD", repo)
        payload["workspacePaths"] = [str(root)]
        payload["toolCall"]["args"]["Cwd"] = str(path)
        result = run(payload, home)
        assert result.stdout and json.loads(result.stdout)["decision"] == "force_ask", (
            path,
            result,
        )


def test_sandbox_git_global_options(root, home, repo, single):
    for command in (
        "git -C . clean -fdx",
        "git -c x=y reset --hard",
        "git --no-pager -C. -cx=y clean -fdx",
        "git --git-dir=.git --work-tree=. reset --hard",
        "git --git-dir .git --work-tree . clean -fdx",
    ):
        result = run(bypass(command, repo, False), home)
        assert force_asked(result, SANDBOX_ASK_REASON), (command, result)
    assert passed(run(bypass("git -c x=y status", repo, False), home))


def test_send_input(root, home, repo, single):
    args = {"Action": "send_input", "Input": PUSH_MAIN, "TaskId": "c/task-1"}
    result = run(agy(None, repo, tool="manage_task", args=args), home)
    assert json.loads(result.stdout)["decision"] == "deny", result


def test_other_tool(root, home, repo, single):
    assert passed(run(agy(PUSH_MAIN, repo, tool="view_file"), home))
    status = {"Action": "status", "Input": PUSH_MAIN, "TaskId": "c/task-1"}
    assert passed(run(agy(None, repo, tool="manage_task", args=status), home))
    assert log_lines(home) == []


def test_bad_input(root, home, repo, single):
    for bad in ("not json", "{}", json.dumps(agy(PUSH_MAIN))):
        before = len(log_lines(home))
        assert passed(run(bad, home)), bad
        lines = log_lines(home)
        assert len(lines) == before + 1, (bad, lines)
        assert re.match(r"\d{4}-\d\d-\d\dT\S+ guard-bash-agy fail-open: ", lines[-1])


def test_guard_crash(root, home, repo, single):
    crash = fake_adapter(
        root, "import sys\nprint('boom', file=sys.stderr)\nsys.exit(1)\n"
    )
    assert passed(run(agy(PUSH_MAIN, repo), home, adapter=crash))
    lines = log_lines(home)
    assert len(lines) == 1 and "exit 1: boom" in lines[0], lines


def main():
    failed = []
    for name, test in [(n, f) for n, f in globals().items() if n.startswith("test_")]:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            try:
                test(root, *setup(root))
                print(f"ok {name}")
            except Exception as exc:
                failed.append(name)
                print(f"FAIL {name}: {type(exc).__name__}: {exc}"[:300])
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
