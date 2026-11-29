#!/usr/bin/env python3
"""Codex's weekly limit from its newest session files, against the pace the week allows."""

import contextlib
import json
import os
import re
import sqlite3
import stat
import sys
import time
from dataclasses import dataclass
from pathlib import Path

LIB = Path(__file__).resolve().parent
if str(LIB) not in sys.path:
    sys.path.insert(0, str(LIB))

WEEK_S = 7 * 86400
WEEK_MINUTES = 10080
# The quota all models share; records without a limit_id carry it too.
SHARED_LIMITS = (None, "codex")
DAYS = 3
FILES = 4
TAIL_BYTES = 256 * 1024
MAX_EPOCH = 10**11
MAX_COUNT = 10**18
MARGIN = "ORCH_CODEX_BUDGET_MARGIN_PCT"
DATABASE = re.compile(r"state_(\d+)\.sqlite\Z")


def store_root(environ=None):
    environ = os.environ if environ is None else environ
    return Path(
        environ.get("CODEX_HOME") or Path(environ.get("HOME") or Path.home()) / ".codex"
    )


def children(path):
    try:
        return sorted((p for p in path.iterdir() if p.is_dir()), reverse=True)
    except OSError:
        return []


def newest_files(root):
    """The FILES newest rollouts by mtime in the DAYS newest sessions/<year>/<month>/<day> folders."""
    days = []
    for year in children(root / "sessions"):
        for month in children(year):
            for day in children(month):
                days.append(day)
                if len(days) == DAYS:
                    break
            if len(days) == DAYS:
                break
        if len(days) == DAYS:
            break
    found = []
    for day in days:
        try:
            paths = list(day.glob("rollout-*.jsonl"))
        except OSError:
            continue
        for path in paths:
            with contextlib.suppress(OSError):
                status = path.stat()
                if stat.S_ISREG(status.st_mode):
                    found.append((status.st_mtime, path))
    return [path for _, path in sorted(found, reverse=True)[:FILES]]


def nonblocking(path, flags):
    return os.open(path, flags | os.O_NONBLOCK)


def tail_lines(path):
    with open(path, "rb", opener=nonblocking) as stream:
        if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
            raise OSError(f"{path}: not a regular file")
        stream.seek(0, 2)
        size = stream.tell()
        offset = max(0, size - TAIL_BYTES)
        # One byte before the tail tells whether its first line is complete.
        start = max(0, offset - 1)
        stream.seek(start)
        data = stream.read(size - start)
    if offset:
        data = data.partition(b"\n")[2]
    return data.splitlines()


def number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def in_range(value, top):
    """A number from 0 up to `top`; NaN and infinities are outside."""
    return number(value) and 0 <= value < top


def token_counts(path):
    """The payloads of the `token_count` events in the file's tail, newest first."""
    for line in reversed(tail_lines(path)):
        if b'"token_count"' not in line:
            continue
        try:
            row = json.loads(line)
        except (ValueError, RecursionError):
            continue
        payload = row.get("payload") if isinstance(row, dict) else None
        if isinstance(payload, dict) and payload.get("type") == "token_count":
            yield payload


def weekly_window(rate_limits):
    """The shared quota's weekly window in one record, or None."""
    if (
        not isinstance(rate_limits, dict)
        or rate_limits.get("limit_id") not in SHARED_LIMITS
    ):
        return None
    for name in ("primary", "secondary"):
        window = rate_limits.get(name)
        if (
            isinstance(window, dict)
            and window.get("window_minutes") == WEEK_MINUTES
            and in_range(window.get("used_percent"), MAX_COUNT)
            and in_range(window.get("resets_at"), MAX_EPOCH)
        ):
            return window
    return None


def reading(root):
    """{used, resets_at}: the highest use of the latest weekly window in the newest session files, or None."""
    found = []
    for path in newest_files(root):
        try:
            windows = (weekly_window(p.get("rate_limits")) for p in token_counts(path))
            window = next((w for w in windows if w), None)
        except OSError:
            continue
        if window:
            found.append((float(window["resets_at"]), float(window["used_percent"])))
    if not found:
        return None
    resets_at, used = max(found)
    return {"used": used, "resets_at": resets_at}


def session_tokens(path):
    """total_token_usage.total_tokens of the last `token_count` event in a rollout, or None."""
    payload = next(token_counts(path), None)
    info = (payload or {}).get("info")
    total = info.get("total_token_usage") if isinstance(info, dict) else None
    value = total.get("total_tokens") if isinstance(total, dict) else None
    return int(value) if in_range(value, MAX_COUNT) and value == int(value) else None


def rollout_for(root, session):
    """The rollout file of a session, from the newest state_<n>.sqlite, when it lies under sessions/."""
    root = root.resolve()
    matches = (
        (DATABASE.fullmatch(path.name), path) for path in root.glob("state_*.sqlite")
    )
    databases = [(int(match[1]), path) for match, path in matches if match]
    if not databases:
        return None
    uri = max(databases)[1].as_uri() + "?mode=ro"
    with contextlib.closing(sqlite3.connect(uri, timeout=0.1, uri=True)) as db:
        row = db.execute(
            "SELECT rollout_path FROM threads WHERE id=?", (session,)
        ).fetchone()
    if not row or not isinstance(row[0], str):
        return None
    path = Path(row[0]).resolve()
    return path if path.is_relative_to((root / "sessions").resolve()) else None


def worker_tokens(root, session):
    """The session's total tokens, cached input included; None when unreadable."""
    try:
        path = rollout_for(root, session)
        return session_tokens(path) if path else None
    except (OSError, ValueError, sqlite3.Error):
        return None


@dataclass
class Verdict:
    state: str
    used: float = 0.0
    allowed: float = 0.0
    resets_at: float = 0.0

    @property
    def over(self):
        return self.state == "over"


def pace(found, now, margin):
    """`over` when use is past the week's elapsed share plus the margin; never with a margin of 100 or more."""
    if not found:
        return Verdict("unknown")
    if found["resets_at"] <= now:
        return Verdict("reset", resets_at=found["resets_at"])
    elapsed = min(max((now - (found["resets_at"] - WEEK_S)) / WEEK_S, 0.0), 1.0)
    allowed = elapsed * 100 + margin
    state = "over" if margin < 100 and found["used"] > allowed else "ok"
    return Verdict(state, found["used"], allowed, found["resets_at"])


def when(epoch):
    return time.strftime("%Y-%m-%d %H:%M", time.localtime(epoch))


def line(verdict):
    if verdict.state == "unknown":
        return "codex weekly: unknown (no Codex session file with a weekly limit)"
    if verdict.state == "reset":
        return f"codex weekly: unknown (window reset at {when(verdict.resets_at)})"
    word = "over pace" if verdict.over else "on pace"
    return (
        f"codex weekly: {verdict.used:g}% used, pace allows {verdict.allowed:.0f}%"
        f" ({word}), resets {when(verdict.resets_at)}"
    )


def valid_margin(text):
    """The margin setting as a number from 0 to 100; an exported value skips the file's range check."""
    value = float(text)
    if not 0 <= value <= 100:
        raise ValueError(f"{MARGIN} must be a number from 0 to 100, not {text}")
    return value


def margin(environ=None):
    import orch_settings  # needs a newer Python than the rest of this module

    environ = os.environ if environ is None else environ
    values = orch_settings.resolved_global(orch_settings.config_path(environ), environ)
    return valid_margin(values[MARGIN])


def check(environ=None, now=None):
    environ = os.environ if environ is None else environ
    return pace(
        reading(store_root(environ)),
        time.time() if now is None else now,
        margin(environ),
    )


def refusal(verdict, what):
    return (
        f"{what}: Codex weekly use {verdict.used:g}% is over pace"
        f" ({verdict.allowed:.0f}% allowed now, budget.codex_margin_pct included;"
        f" resets {when(verdict.resets_at)}). Use a Claude tier instead."
    )


def main(argv):
    what = argv[1] if len(argv) > 1 else "codex"
    try:
        verdict = check()
    except (OSError, ValueError, KeyError) as error:
        print(f"{what}: settings unreadable ({error})", file=sys.stderr)
        return 2
    if verdict.over:
        print(refusal(verdict, what), file=sys.stderr)
        return 1
    if verdict.state != "ok":
        print(f"{what}: {line(verdict)}; starting anyway", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
