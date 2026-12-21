"""Compare guard behavior where the legacy cases change real files or hook input."""

import json
import os
import runpy
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GUARD = ROOT / "hooks/guard-bash.py"
BINARY = sys.argv[1]
COUNT = 0


def invoke(args, payload):
    return subprocess.run(
        args, input=payload, text=True, capture_output=True, timeout=10
    )


def compare(payload, mode=""):
    global COUNT
    bash = mode != "--agy"
    script = GUARD if bash else GUARD.with_name("guard-bash-agy.py")
    args = [mode] if mode and bash else []
    expected = invoke([sys.executable, str(script), *args], payload)
    actual = invoke([BINARY, "guard", *([mode] if mode else [])], payload)
    assert actual.returncode == expected.returncode, (payload, actual, expected)
    assert actual.stderr == expected.stderr, (payload, actual.stderr, expected.stderr)
    if bash or not expected.stdout:
        assert actual.stdout == expected.stdout
    else:
        assert json.loads(actual.stdout) == json.loads(expected.stdout)
    COUNT += 1


def input_cases(repo):
    event = {"cwd": str(repo), "tool_input": {"command": "git push origin main"}}
    for data in (
        "{",
        "{}",
        json.dumps({**event, "cwd": 123}),
        json.dumps({**event, "tool_name": "Read"}),
        json.dumps({**event, "tool_input": {"command": 'git commit -m "unterminated'}}),
        json.dumps({"tool_input": event["tool_input"]}),
    ):
        compare(data)
    compare("{}", "--strict-errors")
    for command in ("git status", "git push origin main"):
        call = {"name": "run_command", "args": {"CommandLine": command}}
        compare(json.dumps({"toolCall": call, "cwd": str(repo)}), "--agy")
    compare("{", "--agy")


def repositories(repo, check):
    subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)
    (repo / "app").mkdir()
    check("git push", repo)
    check("git grep needle", repo)
    config = repo / ".orchestration.toml"
    config.write_text("[guard]\nbig_repo = true\n")
    check("git grep needle", repo)
    check("git grep needle", repo / "app")
    os.environ["ORCH_BIG_REPO"] = "0"
    check("git grep needle", repo)
    del os.environ["ORCH_BIG_REPO"]
    local = repo / ".orchestration.local.toml"
    local.write_text("[guard]\nbig_repo = false\n")
    check("git grep needle", repo)
    local.unlink()
    for broken in (
        b"[guard\n",
        b'[guard]\nbig_repo = "yes"\n',
        b"[heavy_slots]\nmax = 2\n",
        b"[guard]\nbig_repo = true\n# \xff\n",
        b"[guard]\nunknown = true\n",
    ):
        config.write_bytes(broken)
        for command in (
            "git grep needle",
            "git cat-file --batch-all-objects --batch",
            "git ls-tree -r HEAD | git cat-file --batch",
            "git cat-file -p HEAD",
            "git status",
        ):
            check(command, repo)


def large_commands(scripts, check):
    zeros = "0" * 65536
    for command in (
        f"printf '%{zeros}!'",
        f"printf '%{zeros}!' > out.txt; pkill -f vite",
        f"printf '%{zeros}!' | wc -c",
        f"echo '%{zeros}!' > out.txt",
        " " * 128000 + "git push origin main",
        "command -" + "v" * 128000 + "$; git push origin main",
        "command -" + "vp" * 64000 + "$; git push origin main",
        "timeout 5 echo" + " agy" * 32000,
        "pgrep -f vite | xargs " + "-pp " * 40 + "ki",
    ):
        check(command, scripts)


def scripts_on_disk(scripts, check):
    (scripts / "kills.sh").write_text("pkill -f vite\n")
    (scripts / "fan.sh").write_text(f"bash {scripts}/fan.sh\n" * 120)
    (scripts / "big.sh").write_text('if [ -n "$X" ]; then echo "checking $X" >&5; fi\n' * 6000)
    (scripts / "many.sh").write_text("cat <<EOF\n" * 6000)
    for name in ("a40.sh", "b40.sh"):
        (scripts / name).write_text("echo ok\n" * 5000)
    for n in range(40):
        (scripts / f"bulk{n}.sh").write_text("echo ok\n" * 7500)
    bulk = [f"bash {scripts}/bulk{n}.sh" for n in range(40)]
    harmless = "echo -e '" + "echo \\x41\\x42 " * 4000 + "'"
    for command in (
        "bash fan.sh",
        "bash big.sh",
        "bash many.sh",
        "cat " + "big.sh " * 100 + "| bash",
        "cat a40.sh b40.sh | sh",
        "echo 'echo done' >> big.sh; bash big.sh",
        "echo 'alias ll=ls' >> big.sh && source big.sh",
        "; ".join(bulk),
        "; ".join([*bulk[:5], "bash kills.sh"]),
        (harmless + " | sh; ") * 3 + "printf 'pkill -f vite\\n' | sh",
        (harmless + " >> run.log; ") * 3,
        (harmless + " | wc -c; ") * 3,
        "bash $TMPDIR/scripts/kills.sh",
        "bash $HOME/kills.sh",
        "bash ${HOME}/kills.sh",
        "bash ~/kills.sh",
    ):
        check(command, scripts)


def main(root):
    os.environ.update(HOME=str(root), ORCH_ENV="none", TMPDIR=str(root))
    for key in ("ORCH_CONFIG", "ORCH_BIG_REPO"):
        os.environ.pop(key, None)
    (root / ".claude/hooks").mkdir(parents=True)
    scripts = root / "scripts"
    scripts.mkdir()
    (root / "kills.sh").write_text("pkill -f vite\n")
    evaluate = runpy.run_path(str(GUARD))["evaluate"]

    def check(command, cwd):
        global COUNT
        reason = evaluate(command, cwd)
        payload = json.dumps({"cwd": str(cwd), "tool_input": {"command": command}})
        result = invoke([BINARY, "guard"], payload)
        want = (2, reason + "\n") if reason else (0, "")
        assert not result.stdout and (result.returncode, result.stderr) == want, (
            command[:100], result.returncode, result.stderr, want
        )
        COUNT += 1

    repo = root / "repo"
    repositories(repo, check)
    input_cases(repo)
    large_commands(scripts, check)
    scripts_on_disk(scripts, check)
    print(f"{COUNT} live hook comparisons")


with tempfile.TemporaryDirectory() as folder:
    main(Path(folder).resolve())
