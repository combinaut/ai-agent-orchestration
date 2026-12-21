"""Refresh the in-memory parity fixture with python3 tests/guard/record.py."""

import ast
import gzip
import json
import os
import runpy
import tempfile
from pathlib import Path

TESTS = Path(__file__).resolve().parents[1]
rows = []
files = {}
git = {}
dirs = {}
reasons = []


def record(root, cases, guard, hook):
    read = guard.git_read

    def cached(cwd, opts, *args):
        key = "\t".join([str(Path(cwd).resolve()), *opts, *args])
        if key not in git:
            git[key] = read(cwd, opts, *args)
        return git[key]

    guard.git_read = cached
    for path in sorted(root.rglob("*")):
        if path.is_dir() and path.name in (".git", "worktrees"):
            dirs[str(path)] = str(path.resolve())
        if any(part.endswith(".git") for part in path.parts) or ".claude" in path.parts:
            continue
        if path.is_dir():
            dirs[str(path)] = str(path.resolve())
        elif path.is_fifo():
            files[str(path)] = None
        elif path.is_file():
            files[str(path)] = path.read_text(errors="replace")[:1048577]
    for name, command, deny, cwd in cases:
        result = hook(command, cwd)
        assert result.returncode == 2 * deny, (name, result.stderr)
        reason = result.stderr.strip()
        if reason not in reasons:
            reasons.append(reason)
        rows.append([name, command, str(cwd), reasons.index(reason)])
    return (
        json.dumps([rows, reasons, files, git, dirs])
        .replace(str(root.resolve()), "/fixture")
        .replace(str(root), "/fixture")
    )


def agy_cases():
    suite = runpy.run_path(str(TESTS / "guard-bash-agy.test.py"))
    decision = suite["decision"]
    events = []
    contracts = []

    def capture(payload, home, adapter=None):
        answer = decision(payload, home, adapter)
        if adapter:
            source = (adapter.parent / "guard-bash.py").read_text()
            if "sys.stdout.buffer.write" in source:
                tree = ast.parse(source)
                data = [ast.literal_eval(stmt.value.args[0]) for stmt in tree.body[1:]]
                stdout, stderr, code = data
                contracts.append(
                    [code, stdout.decode(errors="replace"), stderr.decode(), answer]
                )
            return answer
        events.append([payload, answer])
        return answer

    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        home, repo = suite["setup"](root)
        decision.__globals__["decision"] = capture
        for key, test in suite.items():
            if key.startswith("test_"):
                test(root, home, repo)
            if key == "test_malformed_events_block":
                break
        (home / ".claude/hooks/guard-bash.log").unlink()
        suite["test_shared_decision_contract"](root, home, repo)
        return json.dumps([events, contracts]).replace(temp, "/agy")


if __name__ == "__main__":
    os.environ["ORCH_ENV"] = "none"
    path = TESTS / "guard-bash.test.py"
    source, marker, _ = path.read_text().partition(
        "    failed = []\n    for name, command, deny, cwd in cases:"
    )
    assert marker
    source += "    data = record(root, cases, guard, hook_in_process)\n"
    scope = {"__file__": str(path), "record": record}
    exec(compile(source, str(path), "exec"), scope)
    data = "[" + scope["data"] + "," + agy_cases() + "]"
    target = Path(__file__).with_name("cases.json.gz")
    target.write_bytes(gzip.compress(data.encode(), mtime=0))
    print(len(rows), len(reasons))
