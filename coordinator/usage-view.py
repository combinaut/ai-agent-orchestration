#!/usr/bin/env python3
"""Show AI usage in a terminal or a Herdr popup."""

import os
import sys
import threading
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "watchers"))
sys.path.insert(0, str(ROOT.parent / "lib"))

import orch_settings  # noqa: E402
import popup_terminal  # noqa: E402
import sidebar_rows  # noqa: E402
import todo_popup  # noqa: E402
import usage_data as data  # noqa: E402
from popup_terminal import ESCAPES, fit, split_input  # noqa: E402
from reminder_picker import RESET, SGR, cells  # noqa: E402
from usage_data import duration, pace, reserve, style  # noqa: E402

TABS = ("Overview", *data.PROVIDERS.values())
REFRESH_INTERVAL = 30
JUST_NOW_S = 60
VALUE_COLUMN = 13
PERCENT_WIDTH = len("100.0% left")
BAR_WIDTH = 20
BAR = "\U0001fb0b"  # middle third of the cell
# Tells the empty part apart without colour.
PLAIN_REST = "─"
ARROWS = {
    f"\x1b{lead}{key}": name
    for lead in ("[", "O")
    for key, name in zip("ABCD", ("up", "down", "right", "left"))
}


def clean(value):
    return "".join(char if char.isprintable() else "�" for char in str(value))


def quota_bar(left, tick, provider, color):
    filled = round(BAR_WIDTH * left / 100)
    full = style(BAR, provider, color)
    rest = style(BAR if color else PLAIN_REST, "secondary", color)
    cell_list = [full] * filled + [rest] * (BAR_WIDTH - filled)
    if tick is not None:
        cell_list[tick] = style("▎", "short", color)
    return "".join(cell_list)


def limit_lines(
    window, now, provider, color, overview=False, missing="unknown", note=None
):
    label = f"  {clean(window.label)}"
    label_width = cells(label)
    lines = []
    indent = " " * VALUE_COLUMN
    if label_width >= VALUE_COLUMN:
        lines.append(label)
        prefix = indent
    else:
        prefix = label + " " * (VALUE_COLUMN - label_width)
    if window.reset is not None and window.reset <= now:
        return [*lines, f"{prefix}unknown"]
    if missing != "unknown" and window.used is None and window.reset is None:
        return [*lines, f"{prefix}{missing}"]
    reset_text = "reset unknown"
    if window.reset is not None:
        reset_text = (
            "resets in " + duration(window.reset - now)
            if overview
            else "resets "
            + datetime.fromtimestamp(window.reset).strftime("%a %d %b %H:%M")
        )
    reset = style(reset_text, "secondary", color)
    if window.used is None:
        return [*lines, f"{prefix}unknown  {reset}"]
    status, time_left = pace(window, now)
    left = 100 - window.used
    tick = None
    if status == "short":
        tick = min(BAR_WIDTH - 1, int(BAR_WIDTH * time_left / (window.reset - now)))
    bar = quota_bar(left, tick, provider, color)
    message = {
        "good": "lasts until reset",
        "tight": "tight · lasts until reset",
        "short": f"runs out in {duration(time_left)}"
        if time_left
        else "at this pace, already out",
        "unknown": "pace unknown",
    }[status]
    if spare := reserve(window, now):
        message = f"{spare}% in reserve · {message}"
    reading = style(message, "secondary" if status == "unknown" else status, color)
    if note:
        reading += style(" · " + note, "secondary", color)
    percentage = f"{left:.1f}% left"
    return [
        *lines,
        f"{prefix}{percentage:<{PERCENT_WIDTH}}  {bar}  {reset}",
        f"{indent}{reading}",
    ]


def limits_for(snapshot, provider, overview):
    available = snapshot.limits.get(provider, [])
    wanted = data.OVERVIEW[provider]
    index = {window.label: window for window in available}
    if overview:
        return [index.get(label, data.Window(label)) for label in wanted]
    return available + [data.Window(label) for label in wanted if label not in index]


def merge_account(current, previous):
    if current.known or previous is None:
        return current
    return replace(current, email=previous.email)


def refresh_limits(current, previous):
    def identity(window):
        return (window.bucket_id, window.duration) if window.bucket_id else window.label

    limits = current.limits.copy()
    for provider, windows in previous.limits.items():
        reported = limits.get(provider, [])
        seen = {identity(window) for window in reported}
        limits[provider] = reported + [
            replace(window, used=None, reset=None, observed=None)
            for window in windows
            if identity(window) not in seen
        ]
    if gemini := limits.get("gemini"):
        visible_groups = {
            window.quota_group
            for window in gemini
            if window.used != 0 or window.reset is not None
        }
        limits["gemini"] = [
            window
            for window in gemini
            if window.quota_group is None or window.quota_group in visible_groups
        ]
    accounts = previous.accounts | {
        provider: merge_account(account, previous.accounts.get(provider))
        for provider, account in current.accounts.items()
    }
    return replace(current, limits=limits, accounts=accounts)


def cost_rows(costs, width):
    amounts = [
        f"${cost:,.2f}" if cost is not None else "unknown" for _, cost, _ in costs
    ]
    amount_width = max(map(len, amounts))
    number_width = min(width, amount_width) - 1
    amounts = [
        "$" + amount[1:].rjust(number_width) if amount.startswith("$") else amount
        for amount in amounts
    ]
    indent = " " * min(3, max(0, width - amount_width - 3))
    name_width = width - len(indent) - 2 - amount_width
    if name_width < 1:
        for amount in amounts:
            yield amount.rjust(width) if len(amount) <= width else "…"
        return
    labels = []
    for label, cost, missing in costs:
        label = clean(label)
        note = f" ({missing} unpriced)" if cost is not None and missing else ""
        if len(note) >= name_width:
            note = ""
        label_width = name_width - len(note)
        if cells(label) > label_width:
            label = fit(label, label_width - 1).removesuffix(RESET).rstrip() + "…"
        labels.append(label + note)
    column_width = max(map(cells, labels))
    for label, amount in zip(labels, amounts):
        padding = " " * (column_width - cells(label) + 2)
        yield f"{indent}{label}{padding}{amount:>{amount_width}}"


def age_note(stamp, now):
    if now - stamp < JUST_NOW_S:
        return "updated just now"
    return f"updated {duration(now - stamp)} ago"


def provider_name(provider, icons):
    mark = sidebar_rows.vendor_mark(provider, icons)
    name = data.PROVIDERS[provider]
    return f"{mark} {name}" if mark else name


def provider_heading(provider, plan, stamp, refreshing, now, color, icons):
    name = " " + style(provider_name(provider, icons), provider, color)
    age = None
    if refreshing:
        age = "refreshing…"
    elif stamp is not None:
        age = age_note(stamp, now)
    notes = " · ".join(note for note in (plan, age) if note)
    return name + "  " + style(notes, "secondary", color) if notes else name


def limit_rows(snapshot, provider, limits, now, color, overview, missing):
    for limit in limits:
        yield from limit_lines(limit, now, provider, color, overview, missing)
        if provider != "claude" or limit.label != "Weekly":
            continue
        for scoped in snapshot.scoped:
            yield from limit_lines(
                scoped,
                now,
                provider,
                color,
                overview,
                note=age_note(scoped.observed, now),
            )


def content(
    snapshot,
    tab,
    now,
    color,
    width,
    refreshing=frozenset(),
    first=False,
    icons="Off",
):
    overview = tab == 0
    providers = list(data.PROVIDERS) if overview else [list(data.PROVIDERS)[tab - 1]]
    lines = []
    unread_workers = "refreshing…" if first else "unknown"
    for provider in providers:
        workers = [
            worker for worker in snapshot.workers or [] if worker.provider == provider
        ]
        limits = limits_for(snapshot, provider, overview)
        stamp = max(
            (limit.observed for limit in limits if limit.observed is not None),
            default=None,
        )
        loading = first and stamp is None
        account = snapshot.accounts.get(provider, data.Account())
        lines.append(
            provider_heading(
                provider,
                account.plan,
                stamp,
                loading or provider in refreshing,
                now,
                color,
                icons,
            )
        )
        if account.email and not overview:
            lines.append(f"  {'Account':<{VALUE_COLUMN - 2}}{clean(account.email)}")
        missing = "refreshing…" if loading else "unknown"
        lines.extend(
            limit_rows(snapshot, provider, limits, now, color, overview, missing)
        )
        if overview:
            counts = Counter(
                clean(worker.model or "unknown model") for worker in workers
            )
            by_model = ", ".join(
                f"{count} {name}" for name, count in sorted(counts.items())
            )
            count = (
                unread_workers
                if snapshot.workers is None
                else f"{len(workers)} running"
            )
            models = "  " + style(by_model, "secondary", color) if by_model else ""
            divider = (
                style("─" * width, "divider", color)
                if provider != providers[-1]
                else ""
            )
            lines.extend([f"  {'Workers':<{VALUE_COLUMN - 2}}{count}{models}", divider])
            continue
        lines.extend(
            [
                "",
                " "
                + style(
                    "Cumulative costs of sessions closed this week", "heading", color
                ),
            ]
        )
        costs = snapshot.costs if provider == "claude" else None
        if costs:
            lines.extend(cost_rows(costs, width))
        else:
            lines.append("   unknown" if costs is None else "   No closed sessions")
        lines.extend(["", " " + style("Running now", "heading", color)])
        if not workers:
            lines.append(
                "   " + (unread_workers if snapshot.workers is None else "No workers")
            )
        for worker in workers:
            tokens = f"{worker.tokens:,}" if worker.tokens is not None else "unknown"
            lines.append(
                f"   {clean(worker.workspace)}  {clean(worker.name)}  {clean(worker.model or 'unknown model')}  {tokens} tokens"
            )
    return lines


class App:
    def __init__(
        self,
        out,
        refresh,
        size,
        environ,
        saved=data.Snapshot,
        due=lambda _force: set(data.PROVIDERS),
        icons=None,
    ):
        self.out, self.refresh, self.size = out, refresh, size
        self.environ = environ
        self.color = not environ.get("NO_COLOR")
        self.auto_refresh = data.auto_refresh_enabled(environ)
        self.buf = ""
        self.closing = False
        self.tab = self.scroll = 0
        self.due = due
        self.icons = icons
        self.snapshot = refresh_limits(saved(), data.Snapshot())
        self.pending = None
        self.refreshing = set()
        self.collected = False
        self.refresh_requested = True
        self.force_refresh = False
        self.next_refresh = 0
        self.previous = ""

    def tick(self):
        if self.closing:
            return
        now = time.monotonic()
        due = self.auto_refresh and now >= self.next_refresh
        if self.pending is None and (self.refresh_requested or due):
            force = self.force_refresh
            self.refreshing = self.due(force)
            self.pending = self.refresh(force)
            self.refresh_requested = False
            self.force_refresh = False
            self.next_refresh = now + REFRESH_INTERVAL
        if self.pending is not None and self.pending.done():
            self.snapshot = refresh_limits(self.pending.result(), self.snapshot)
            self.pending = None
            self.refreshing = set()
            self.collected = True
            if now >= self.next_refresh:
                self.next_refresh = now + REFRESH_INTERVAL
        self.draw()

    def feed(self, text):
        keys, self.buf = split_input(self.buf + text)
        for key in keys:
            if key in ESCAPES or key in ("q", "\x03"):
                self.closing = True
                break
            arrow = ARROWS.get(key)
            if arrow in ("left", "right"):
                self.tab = (self.tab + (1 if arrow == "right" else -1)) % len(TABS)
                self.scroll = 0
            elif key in ("1", "2", "3", "4"):
                self.tab = int(key) - 1
                self.scroll = 0
            elif arrow in ("up", "down"):
                self.scroll = max(0, self.scroll + (1 if arrow == "down" else -1))
            elif key == "r" and self.pending is None:
                self.refresh_requested = True
                self.force_refresh = True

    def lone_escape(self):
        if self.buf == "\x1b":
            self.closing = True

    def icon_choice(self):
        probe = self.icons
        if probe is None or not probe.done() or probe.exception():
            return "Off"
        return probe.result()

    def draw(self):
        width, height = self.size()
        hint = "←→/1–4 tab · ↑↓ scroll · r refresh · q close"
        title = (
            " "
            + style("AI usage", "heading", self.color)
            + "   "
            + style(hint, "secondary", self.color)
        )
        icons = self.icon_choice()
        tabs = []
        for idx, tab in enumerate(TABS):
            if idx:
                tab = provider_name(list(data.PROVIDERS)[idx - 1], icons)
            if idx == self.tab:
                tabs.append(style(f"[{tab}]", "active", self.color))
            else:
                shade = list(data.PROVIDERS)[idx - 1] if idx else "secondary"
                tabs.append(style(f" {tab} ", shade, self.color))
        divider = style("─" * width, "secondary", self.color)
        now = time.time()
        body = content(
            self.snapshot,
            self.tab,
            now,
            self.color,
            width,
            self.refreshing,
            first=not self.collected,
            icons=icons,
        )
        if self.tab == 0:
            avoidances = orch_settings.worker_avoidances(self.environ, now)
            details = [
                f"{data.PROVIDERS[family]} until {datetime.fromtimestamp(until):%a %H:%M}"
                for family, until in sorted(avoidances.items())
            ]
            if details:
                body[:0] = [" New workers avoid " + detail for detail in details]
        room = max(0, height - 3)
        self.scroll = min(self.scroll, max(0, len(body) - room))
        lines = [
            title,
            " " + " ".join(tabs),
            divider,
            *body[self.scroll : self.scroll + room],
        ]
        rows = "\r\n".join(fit(line, width) for line in lines[:height])
        if not self.color:
            rows = SGR.sub("", rows)
        if rows != self.previous:
            self.out.write("\033[H\033[2J" + rows)
            self.out.flush()
            self.previous = rows


def stop(*_):
    sys.exit(143)


def main():
    todo_popup.configure(
        __file__,
        "combinaut.usage",
        "ORCH_USAGE_POPUP_TOKEN",
        "usage-popup",
        "AI usage popup",
    )
    if "--open-popup" in sys.argv[1:]:
        return todo_popup.open_popup(keep_existing=True)
    stop_refresh = threading.Event()
    with (
        ThreadPoolExecutor(max_workers=1) as pool,
        ThreadPoolExecutor(max_workers=1) as probes,
    ):
        icons = probes.submit(sidebar_rows.icon_choice)

        def refresh(force):
            return pool.submit(data.collect, stop_refresh.is_set, force=force)

        try:
            popup_terminal.serve(
                lambda out: App(
                    out,
                    refresh,
                    os.get_terminal_size,
                    os.environ,
                    saved=data.saved_snapshot,
                    due=data.providers_due,
                    icons=icons,
                ),
                "--popup" in sys.argv[1:],
                stop,
            )
        finally:
            stop_refresh.set()


if __name__ == "__main__":
    sys.exit(main())
