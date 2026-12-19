"""Read the quota, cost and live worker records for the AI usage popup."""

from __future__ import annotations

import fcntl
import heapq
import json
import logging
import os
import select
import sqlite3
import subprocess
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from pathlib import Path

import question_remind
import sidebar_rows
from reminder_picker import RESET
from usage_records import (
    FRESH_S,
    LedgerUnreadable,
    array,
    cost_of,
    ledger_sessions,
    mapping,
    number,
    quota_sample,
)

WEEK = 7 * 86400
FIVE_HOURS = 5 * 3600
OUTPUT_MAX = 1024 * 1024
PROBE_TIMEOUT = 6
TAIL_BYTES = 256 * 1024
ROLLOUTS_MAX = 48
PROVIDERS = {"claude": "Claude", "codex": "Codex", "gemini": "Gemini"}
PROVIDER_TAGS = (("claude", "C"), ("codex", "X"), ("gemini", "G"))
PALETTE = {
    "claude": "\033[38;2;184;87;58m",
    "codex": "\033[38;2;0;125;139m",
    "gemini": "\033[38;2;56;128;74m",
    "good": "\033[38;2;56;128;74m",
    "tight": "\033[38;2;151;110;16m",
    "short": "\033[38;2;202;67;63m",
    "secondary": "\033[38;2;117;117;117m",
    "divider": "\033[2m",
    "active": "\033[1;7m",
    "heading": "\033[1m",
}
REFRESH_INTERVAL = 60
GEMINI_REFRESH_INTERVAL = 5 * 60
FIRST_PAINT_WORKER_BUDGET = 0.2
CLAUDE_CONFIG_MAX = 8 * 1024 * 1024
SCOPED_LIMITS_MAX = 8
EMAIL_MAX = 254
CLAUDE_PLANS = {
    "claude_pro": "Pro",
    "claude_max": "Max",
    "claude_team": "Team",
    "claude_enterprise": "Enterprise",
}
CLAUDE_MAX_SIZES = {
    "default_claude_max_5x": "5x",
    "default_claude_max_20x": "20x",
}
CODEX_PLANS = {
    "free": "Free",
    "go": "Go",
    "plus": "Plus",
    "pro": "Pro",
    "prolite": "Pro Lite",
    "promax": "Pro Max",
    "team": "Team",
    "business": "Business",
    "enterprise": "Enterprise",
    "edu": "Edu",
}
AUTO_REFRESH_SETTING = "ORCH_HERDR_USAGE_AUTO_REFRESH"
OVERVIEW = {
    "claude": ("Weekly",),
    "codex": ("Weekly",),
    "gemini": ("5-hour", "Weekly"),
}
AGY_USAGE = ("agy", "-p", "/usage", "--output-format", "json")
INITIALIZE_REQUEST, QUOTA_REQUEST, ACCOUNT_REQUEST = 1, 2, 3
ACCOUNT_GRACE = 1.0


@dataclass(frozen=True)
class Window:
    label: str
    used: float | None = None
    reset: float | None = None
    duration: float | None = None
    observed: float | None = None
    bucket_id: str | None = None
    quota_group: str | None = None


@dataclass(frozen=True)
class Account:
    plan: str | None = None
    email: str | None = field(default=None, repr=False)
    known: bool = field(default=True, compare=False)
    """False when the account read gave no answer."""


@dataclass
class Snapshot:
    limits: dict = field(default_factory=dict)
    costs: list | None = None
    workers: list | None = None
    accounts: dict = field(default_factory=dict)
    scoped: list = field(default_factory=list)
    """Claude's per-model limits, for display only."""


def pace(window, now):
    if (
        window.used is None
        or window.reset is None
        or window.reset <= now
        or window.duration is None
        or window.observed is None
    ):
        return "unknown", None
    if window.used >= 100:
        return "short", 0
    elapsed = window.observed - (window.reset - window.duration)
    if elapsed <= 0:
        return "unknown", None
    if not window.used:
        return "good", None
    rate = window.used / elapsed
    depletion = window.observed + (100 - window.used) / rate
    if depletion < window.reset:
        return "short", max(0, depletion - now)
    if (depletion - window.reset) * rate <= 10:
        return "tight", depletion - now
    return "good", depletion - now


def reserve(window, now):
    """Whole percent of the window passed but not used at the reading, when above zero."""
    if pace(window, now)[0] == "unknown":
        return None
    elapsed = window.observed - (window.reset - window.duration)
    spare = round(100 * elapsed / window.duration - window.used)
    return spare if spare > 0 else None


def duration(seconds):
    minutes = max(int(seconds // 60), 0)
    if not minutes:
        return "<1m"
    days, short = divmod(minutes, 24 * 60)
    hours, minutes = divmod(short, 60)
    parts = [
        f"{value}{unit}"
        for value, unit in ((days, "d"), (hours, "h"), (minutes, "m"))
        if value
    ]
    return " ".join(parts[:2])


def epoch(value):
    if number(value):
        return value if 0 < value < 253402300799 else None
    try:
        stamp = datetime.fromisoformat(value)
        return epoch(stamp.timestamp()) if stamp.tzinfo is not None else None
    except (OverflowError, ValueError, TypeError):
        return None


def window(label, used, reset, duration, observed, *, bucket_id=None, quota_group=None):
    used = used if number(used) and 0 <= used <= 100 else None
    return Window(label, used, epoch(reset), duration, observed, bucket_id, quota_group)


def claude_limits(home, now):
    directory = home / ".claude/context-usage"
    limits = []
    for label, prefix, duration in (
        ("5-hour", "five_hour", FIVE_HOURS),
        ("Weekly", "seven_day", WEEK),
        ("Gateway spend", "spend_limit", None),
    ):
        sample = quota_sample(directory, now, prefix)
        if sample:
            reset, used, observed = sample
            limits.append(window(label, used, reset, duration, observed))
        elif prefix == "seven_day":
            limits.append(Window(label))
    return limits


def known(table, key):
    return table.get(key) if isinstance(key, str) else None


def email_address(value):
    usable = isinstance(value, str) and "@" in value and len(value) <= EMAIL_MAX
    return value if usable and value.isprintable() else None


def read_claude_config(home):
    path = home / ".claude.json"
    try:
        if not path.is_file():
            return {}
        with path.open("rb") as stream:
            raw = stream.read(CLAUDE_CONFIG_MAX + 1)
        return mapping(json.loads(raw)) if len(raw) <= CLAUDE_CONFIG_MAX else {}
    except (OSError, ValueError, RecursionError):
        return {}


def claude_plan(account):
    plan = known(CLAUDE_PLANS, account.get("organizationType"))
    size = known(CLAUDE_MAX_SIZES, account.get("organizationRateLimitTier"))
    return f"{plan} {size}" if plan == "Max" and size else plan


def scoped_window(entry, observed):
    entry = mapping(entry)
    name = mapping(mapping(entry.get("scope")).get("model")).get("display_name")
    if entry.get("kind") != "weekly_scoped" or not isinstance(name, str) or not name:
        return None
    return window(name, entry.get("percent"), entry.get("resets_at"), WEEK, observed)


def scoped_limits(config, account, now):
    usage = mapping(config.get("cachedUsageUtilization"))
    owner = account.get("accountUuid")
    fetched = usage.get("fetchedAtMs")
    if not owner or usage.get("accountUuid") != owner or not number(fetched):
        return []
    entries = array(mapping(usage.get("utilization")).get("limits"))
    windows = (scoped_window(entry, fetched / 1000) for entry in entries)
    return [item for item in windows if current_reading(item, now)][:SCOPED_LIMITS_MAX]


def claude_profile(home, now):
    """The signed-in Claude account and its per-model limits, as Claude Code saved them."""
    config = read_claude_config(home)
    account = mapping(config.get("oauthAccount"))
    return (
        Account(claude_plan(account), email_address(account.get("emailAddress"))),
        scoped_limits(config, account, now),
    )


def read_chunks(proc, until, cancelled):
    size = 0
    fd = proc.stdout.fileno()
    while True:
        remaining = until() - time.monotonic()
        if cancelled() or remaining <= 0:
            raise TimeoutError
        if not select.select([fd], [], [], min(0.2, remaining))[0]:
            continue
        chunk = os.read(fd, min(65536, OUTPUT_MAX + 1 - size))
        if not chunk:
            return
        size += len(chunk)
        if size > OUTPUT_MAX:
            raise ValueError("quota output exceeded limit")
        yield chunk


def json_command(args, cancelled, **kwargs):
    from watcher_runtime import probe_process

    if cancelled():
        return None
    deadline = time.monotonic() + PROBE_TIMEOUT
    try:
        with probe_process(
            args,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            **kwargs,
        ) as proc:
            raw = b"".join(read_chunks(proc, lambda: deadline, cancelled))
            if proc.wait(timeout=max(0, deadline - time.monotonic())) == 0:
                return json.loads(raw)
    except (OSError, ValueError, subprocess.TimeoutExpired):
        pass
    return None


def reply_lines(chunks):
    pending = b""
    for chunk in chunks:
        *lines, pending = (pending + chunk).split(b"\n")
        for line in lines:
            yield mapping(json.loads(line))


def request_usage(send, wanted):
    send(method="initialized")
    if ACCOUNT_REQUEST in wanted:
        send(id=ACCOUNT_REQUEST, method="account/read", params={"refreshToken": False})
    send(id=QUOTA_REQUEST, method="account/rateLimits/read")


def codex_rpc(cancelled, account=None):
    """The quota result, or None. A given `account` is filled from account/read."""
    from watcher_runtime import probe_process

    if cancelled():
        return None
    wanted = {QUOTA_REQUEST}
    if account is not None:
        wanted.add(ACCOUNT_REQUEST)
    replies = {}
    deadline = time.monotonic() + PROBE_TIMEOUT
    try:
        with probe_process(
            ["codex", "app-server", "--listen", "stdio://"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        ) as proc:

            def send(**message):
                proc.stdin.write(
                    json.dumps({"jsonrpc": "2.0", **message}).encode() + b"\n"
                )
                proc.stdin.flush()

            send(
                id=INITIALIZE_REQUEST,
                method="initialize",
                params={"clientInfo": {"name": "orch-usage", "version": "1"}},
            )
            chunks = read_chunks(proc, lambda: deadline, cancelled)
            for reply in reply_lines(chunks):
                key = reply.get("id")
                if key == INITIALIZE_REQUEST:
                    if "result" not in reply:
                        break
                    request_usage(send, wanted)
                elif key in wanted:
                    replies[key] = reply.get("result")
                    if key == QUOTA_REQUEST:
                        deadline = min(deadline, time.monotonic() + ACCOUNT_GRACE)
                    if wanted <= replies.keys():
                        break
    except (OSError, ValueError):
        pass
    if account is not None:
        account.update(mapping(replies.get(ACCOUNT_REQUEST)))
    quota = replies.get(QUOTA_REQUEST)
    return quota if isinstance(quota, dict) else None


def codex_windows(bucket, observed, limit_id, *, rollout=False):
    name = bucket.get("limit_name" if rollout else "limitName") or limit_id
    prefix = "" if limit_id == "codex" else f"{name} "
    limits = []
    for key in ("primary", "secondary"):
        entry = mapping(bucket.get(key))
        minutes = entry.get("window_minutes" if rollout else "windowDurationMins")
        if not number(minutes) or not 0 < minutes <= 525600:
            continue
        label = {300: "5-hour", 10080: "Weekly"}.get(minutes, f"{minutes:g}-minute")
        limits.append(
            window(
                prefix + label,
                entry.get("used_percent" if rollout else "usedPercent"),
                entry.get("resets_at" if rollout else "resetsAt"),
                minutes * 60,
                observed,
                bucket_id=None if limit_id == "codex" else limit_id,
            )
        )
    return limits


def indexed_rollouts(codex_home, cutoff):
    uri = (codex_home / "state_5.sqlite").absolute().as_uri() + "?mode=ro"
    try:
        with closing(sqlite3.connect(uri, uri=True, timeout=0.1)) as conn:
            conn.set_progress_handler(lambda: 1, 1_000_000)
            return {
                Path(path)
                for (path,) in conn.execute(
                    "SELECT rollout_path FROM threads WHERE archived = 0 AND updated_at >= ? "
                    "ORDER BY updated_at DESC LIMIT ?",
                    (cutoff, ROLLOUTS_MAX),
                )
                if path
            }
    except sqlite3.Error:
        return set()


def recent_rollouts(codex_home, now):
    current = datetime.fromtimestamp(now, timezone.utc)
    cutoff = now - FRESH_S
    store = (codex_home / "sessions").absolute()
    indexed = indexed_rollouts(codex_home, cutoff)

    def paths():
        yield from indexed
        dates = {
            stamp.strftime("%Y/%m/%d")
            for moment in (current, current - timedelta(seconds=FRESH_S))
            for stamp in (moment, moment.astimezone())
        }
        for day in dates:
            yield from (
                path
                for path in (store / day).glob("rollout-*.jsonl")
                if path not in indexed
            )

    def candidates():
        root = store.resolve()
        for path in paths():
            try:
                if (
                    path.resolve().is_relative_to(root)
                    and (stamp := path.stat().st_mtime) >= cutoff
                ):
                    yield stamp, path
            except (OSError, RuntimeError):
                continue

    return heapq.nlargest(ROLLOUTS_MAX, candidates())


def rollout_limits(codex_home, now):
    latest = {}
    for _, path in recent_rollouts(codex_home, now):
        try:
            with path.open("rb") as stream:
                stream.seek(0, 2)
                stream.seek(max(0, stream.tell() - TAIL_BYTES))
                rows = stream.read(TAIL_BYTES).splitlines()
        except OSError:
            continue
        for row in reversed(rows):
            if b'"rate_limits"' not in row:
                continue
            try:
                event = mapping(json.loads(row))
            except ValueError:
                continue
            payload = mapping(event.get("payload"))
            rates = mapping(payload.get("rate_limits"))
            stamp = epoch(event.get("timestamp"))
            if (
                payload.get("type") != "token_count"
                or not rates
                or stamp is None
                or not 0 <= now - stamp <= FRESH_S
            ):
                continue
            bucket = rates.get("limit_id") or "codex"
            if isinstance(bucket, str) and stamp > latest.get(bucket, (0, {}))[0]:
                latest[bucket] = stamp, rates
    return [
        limit
        for bucket, (stamp, rates) in sorted(latest.items())
        for limit in codex_windows(rates, stamp, bucket, rollout=True)
    ]


def codex_account(result, seen):
    """The signed-in details to show, or None when this read tells nothing."""
    answered = "account" in seen
    if not answered and result is None:
        return None
    if answered and seen["account"] is None:
        return Account()
    identity = mapping(seen.get("account"))
    quota_plan = mapping(mapping(result).get("rateLimits")).get("planType")
    plan = known(CODEX_PLANS, quota_plan) or known(
        CODEX_PLANS, identity.get("planType")
    )
    return Account(plan, email_address(identity.get("email")), known=answered)


def codex_limits(codex_home, cancelled, *, cached=(), account=None):
    seen = {}
    result = codex_rpc(cancelled, None if account is None else seen)
    if account is not None and (details := codex_account(result, seen)):
        account["codex"] = details
    observed = time.time()
    if result is None:
        if cancelled():
            return None
        fallback = {}
        readings = cached_readings(
            [*cached, *rollout_limits(codex_home, observed)], observed
        )
        for limit in readings:
            key = (limit.bucket_id, limit.duration)
            if key not in fallback or limit.observed > fallback[key].observed:
                fallback[key] = limit
        return list(fallback.values()) or None
    buckets = mapping(result.get("rateLimitsByLimitId"))
    if not buckets:
        buckets = {"codex": result.get("rateLimits")}
    limits = [
        limit
        for key, bucket in buckets.items()
        for limit in codex_windows(mapping(bucket), observed, key)
    ]
    if not cancelled() and not any(
        limit.label == "Weekly"
        and limit.bucket_id is None
        and limit.used is not None
        and limit.reset
        and limit.reset > observed
        for limit in limits
    ):
        fallback = {
            (limit.bucket_id, limit.duration): limit
            for limit in rollout_limits(codex_home, observed)
        }
        fallback.update(
            {
                (limit.bucket_id, limit.duration): limit
                for limit in limits
                if (limit.bucket_id, limit.duration) not in fallback
                or (limit.used is not None and limit.reset and limit.reset > observed)
            }
        )
        return list(fallback.values())
    return limits


def gemini_limits(cancelled):
    with tempfile.TemporaryDirectory(prefix="orch-agy-usage-") as directory:
        path = Path(directory)
        for launcher in ("open", "xdg-open"):
            (path / launcher).symlink_to(
                "/usr/bin/false" if Path("/usr/bin/false").exists() else "/bin/false"
            )
        report = json_command(
            AGY_USAGE,
            cancelled,
            cwd=directory,
            env={
                **os.environ,
                "AGY_CLI_DISABLE_AUTO_UPDATE": "true",
                "BROWSER": str(path / "open"),
                "PATH": directory + os.pathsep + os.environ.get("PATH", os.defpath),
            },
        )
    return gemini_windows(report, time.time())


def gemini_windows(report, now):
    report = mapping(report)
    command = mapping(report.get("command"))
    groups = mapping(command.get("data")).get("groups")
    if (
        report.get("status") != "SUCCESS"
        or command.get("name") != "usage"
        or not isinstance(groups, list)
    ):
        return None
    limits = []
    for group in groups:
        group = mapping(group)
        name = group.get("name")
        if not isinstance(name, str) or not name:
            continue
        quota_group = None if name == "Gemini Models" else name
        for bucket in array(group.get("buckets")):
            bucket = mapping(bucket)
            cadence = bucket.get("window")
            label, duration = {
                "5h": ("5-hour", FIVE_HOURS),
                "weekly": ("Weekly", WEEK),
            }.get(str(cadence), (None, None))
            if label is None:
                continue
            remaining = bucket.get("remaining_fraction")
            used = (
                (1 - remaining) * 100
                if number(remaining) and 0 <= remaining <= 1
                else None
            )
            if quota_group is not None:
                label = f"{name} {label}"
            limits.append(
                window(
                    label,
                    used,
                    bucket.get("reset_time"),
                    duration,
                    now,
                    quota_group=quota_group,
                )
            )
    return limits


def weekly_costs(path, now):
    try:
        rows = ledger_sessions(path)
    except LedgerUnreadable:
        return None
    if rows is None:
        return None
    today = datetime.fromtimestamp(now).astimezone().date()
    monday = datetime.combine(
        today - timedelta(days=today.weekday()), datetime.min.time()
    ).timestamp()
    totals = {}
    for row in rows:
        if not (row.get("model") or "").startswith("claude-"):
            continue
        stamp = epoch(row.get("closed_at"))
        if stamp is None or not monday <= stamp <= now:
            continue
        label = row.get("workspace_label") or "unknown"
        cost = cost_of(row.get("cost_usd") or "")
        values = totals.setdefault(label, [])
        values.append(cost)
    result = []
    for label, costs in totals.items():
        known = [cost for cost in costs if cost is not None]
        result.append((label, sum(known) if known else None, len(costs) - len(known)))
    return sorted(result, key=lambda row: (-(row[1] or 0), row[0]))


def cache_path(home):
    return Path(home) / ".claude/coordinator/usage-cache.json"


def window_to_dict(item):
    return {
        "label": item.label,
        "used": item.used,
        "reset": item.reset,
        "duration": item.duration,
        "observed": item.observed,
        "bucket_id": item.bucket_id,
        "quota_group": item.quota_group,
    }


def window_from_dict(raw):
    entry = mapping(raw)
    label = entry.get("label")
    if not isinstance(label, str) or not label:
        return None
    span = entry.get("duration")
    observed = entry.get("observed")
    bucket_id = entry.get("bucket_id")
    quota_group = entry.get("quota_group")
    return window(
        label,
        entry.get("used"),
        entry.get("reset"),
        span if number(span) and span > 0 else None,
        observed if number(observed) and 0 <= observed < 253402300799 else None,
        bucket_id=bucket_id if isinstance(bucket_id, str) else None,
        quota_group=quota_group if isinstance(quota_group, str) else None,
    )


def read_cache(path, *, missing_ok=True):
    try:
        payload = mapping(json.loads(Path(path).read_text()))
    except FileNotFoundError:
        if not missing_ok:
            raise
        return {}, None
    except (OSError, ValueError):
        return {}, None
    raw_limits = mapping(payload.get("limits"))
    limits = {}
    for provider in PROVIDERS:
        if provider not in raw_limits:
            continue
        limits[provider] = [
            item
            for raw in array(raw_limits.get(provider))
            if (item := window_from_dict(raw)) is not None
        ]
    return limits, epoch(payload.get("gemini_probed_at"))


def write_cache(path, limits, gemini_probed_at):
    payload = {
        "gemini_probed_at": gemini_probed_at,
        "limits": {
            provider: [window_to_dict(item) for item in limits.get(provider, ())]
            for provider in PROVIDERS
        },
    }
    try:
        question_remind.atomic_write(path, json.dumps(payload, sort_keys=True))
    except OSError:
        pass


def weekly_window(limits, provider):
    return next(
        (
            item
            for item in limits.get(provider, ())
            if item.label == "Weekly"
            and item.bucket_id is None
            and item.quota_group is None
        ),
        None,
    )


def current_reading(item, now):
    return (
        item is not None
        and item.used is not None
        and (item.reset is None or item.reset > now)
        and item.observed is not None
        and 0 <= now - item.observed <= FRESH_S
    )


def cached_readings(limits, now):
    return [item for item in limits if current_reading(item, now)]


def cached_fallback(path, now):
    limits, _ = read_cache(path)
    return {provider: cached_readings(items, now) for provider, items in limits.items()}


def style(text, shade, color):
    return PALETTE[shade] + text + RESET if color else text


def summary_line(limits, now, *, color=False, icons="Off"):
    parts = []
    for provider, tag in PROVIDER_TAGS:
        letter = style(
            sidebar_rows.vendor_mark(provider, icons) or tag, provider, color
        )
        item = weekly_window(limits, provider)
        if not current_reading(item, now):
            parts.append(f"{letter} {style('?', 'secondary', color)}")
            continue
        status, _ = pace(item, now)
        shade = "secondary" if status == "unknown" else status
        pct = style(f"{round(item.used)}%", shade, color)
        arrow = style("↑", "short", color) if status == "short" else ""
        parts.append(f"{letter} {pct}{arrow}")
    return " · ".join(parts)


def auto_refresh_enabled(environ):
    import orch_settings

    try:
        settings = orch_settings.resolved_global(
            orch_settings.config_path(environ), environ
        )
    except (orch_settings.ConfigError, OSError) as error:
        logging.getLogger(__name__).warning(
            "Skipping automatic usage collection: %s", error
        )
        return False
    return settings.get(AUTO_REFRESH_SETTING, "1") != "0"


def gemini_due(cached_limits, probed_at, now):
    return (
        "gemini" not in cached_limits
        or probed_at is None
        or not 0 <= now - probed_at < GEMINI_REFRESH_INTERVAL
    )


def providers_due(force):
    """The providers a collect started now reads."""
    cached_limits, probed_at = read_cache(cache_path(Path.home()))
    if force or gemini_due(cached_limits, probed_at, time.time()):
        return set(PROVIDERS)
    return set(PROVIDERS) - {"gemini"}


def collect_limits(home, codex_home, cancelled, now, *, force=False, account=None):
    cache = cache_path(home)
    if cancelled():
        return cached_fallback(cache, now)
    lock_path = cache.with_suffix(".lock")
    try:
        lock_path.parent.mkdir(parents=True, exist_ok=True)
        with lock_path.open("a") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                return cached_fallback(cache, now)
            cached_limits, gemini_probed_at = read_cache(cache)
            claude = claude_limits(home, now)
            codex = codex_limits(
                codex_home,
                cancelled,
                cached=cached_limits.get("codex", ()),
                account=account,
            )
            gemini = None
            due = force or gemini_due(cached_limits, gemini_probed_at, now)
            if due and not cancelled():
                gemini = gemini_limits(cancelled)
                gemini_probed_at = now
            limits = {
                "claude": claude,
                "codex": cached_limits.get("codex", []) if codex is None else codex,
                "gemini": cached_limits.get("gemini", []) if gemini is None else gemini,
            }
            if not cancelled():
                write_cache(cache, limits, gemini_probed_at)
            for provider, sample in (("codex", codex), ("gemini", gemini)):
                if sample is None:
                    limits[provider] = cached_readings(limits[provider], now)
            return limits
    except OSError:
        return cached_fallback(cache, now)


def codex_dir(home):
    return Path(os.environ.get("CODEX_HOME") or home / ".codex")


def ledger_path(home):
    return home / ".claude/coordinator/usage-ledger.tsv"


def worker_readings(home, codex_home, cancelled):
    from usage_workers import live_workers

    return live_workers(
        home, codex_home, lambda args: json_command(args, cancelled), cancelled
    )


def quick_workers(home, codex_home):
    """The running workers, or None when the lookup fails or outlasts the budget."""
    expired = threading.Event()
    pool = ThreadPoolExecutor(max_workers=1)
    lookup = pool.submit(worker_readings, home, codex_home, expired.is_set)
    pool.shutdown(wait=False)
    try:
        return lookup.result(timeout=FIRST_PAINT_WORKER_BUDGET)
    except Exception:  # the popup opens whatever the lookup raises
        return None
    finally:
        expired.set()


def saved_snapshot():
    """What the popup shows before its first collect ends; starts no provider probe."""
    home = Path.home()
    now = time.time()
    claude, scoped = claude_profile(home, now)
    return Snapshot(
        cached_fallback(cache_path(home), now),
        weekly_costs(ledger_path(home), now),
        quick_workers(home, codex_dir(home)),
        {"claude": claude},
        scoped,
    )


def collect(cancelled, *, force=False):
    home = Path.home()
    codex_home = codex_dir(home)
    now = time.time()
    accounts = {}
    limits = collect_limits(
        home, codex_home, cancelled, now, force=force, account=accounts
    )
    accounts["claude"], scoped = claude_profile(home, now)
    return Snapshot(
        limits,
        weekly_costs(ledger_path(home), now),
        worker_readings(home, codex_home, cancelled),
        accounts,
        scoped,
    )
