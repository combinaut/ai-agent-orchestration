"""Trigger Herdr alerts for quota windows projected to run out before reset."""

import contextlib
import fcntl
import json
import os
import time
from pathlib import Path

import orch_settings
import todo_popup
import update_popup
import usage_data
from reminder_picker import remind_until

VIEW = Path(__file__).resolve().parent.parent / "quota-view.py"
PLUGIN = "combinaut.quota"
TOKEN_ENV = "ORCH_QUOTA_POPUP_TOKEN"
STEM = "quota-popup"
POLL_INTERVAL = 120
SETTING = "ORCH_HERDR_QUOTA_POPUP"


def configure_popup():
    todo_popup.configure(VIEW, PLUGIN, TOKEN_ENV, STEM, "quota alert")


def state_path(env):
    return Path(env.get("HOME") or Path.home()) / ".claude/coordinator/quota-popup.json"


@contextlib.contextmanager
def state_lock(env):
    path = state_path(env)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.with_suffix(".lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield path


def enabled(env):
    try:
        settings = orch_settings.resolved_global(orch_settings.config_path(env), env)
    except (orch_settings.ConfigError, OSError):
        return False
    return settings[SETTING] != "0"


def eligible_alert(limits, windows, now):
    for provider in usage_data.PROVIDERS:
        for window in limits.get(provider, ()):
            if window.duration not in (usage_data.WEEK, usage_data.FIVE_HOURS):
                continue
            if window.used is None or 100 - window.used >= 25:
                continue
            pace, remaining = usage_data.pace(window, now)
            if pace != "short":
                continue
            key = json.dumps(
                [
                    provider,
                    int(window.duration),
                    window.bucket_id,
                    window.quota_group,
                    float(window.reset),
                ]
            )
            if key in windows:
                deadline = windows[key].get("remind_at")
                if deadline is None or now < deadline:
                    continue
            return {
                "key": key,
                "provider": provider,
                "label": window.label,
                "reset": window.reset,
                "left": 100 - window.used,
                "remaining": remaining,
                "at": now,
            }
    return None


def current_alert(env):
    state = update_popup.read_state(state_path(env))
    return state.get("active", {}).get(env.get("HERDR_SOCKET_PATH"))


def respond(env, alert, remind, now=None):
    now = time.time() if now is None else now
    with state_lock(env) as path:
        state = update_popup.read_state(path)
        active = state.get("active", {})
        socket = env["HERDR_SOCKET_PATH"]
        if active.get(socket) != alert:
            return
        entry = state["windows"][alert["key"]]
        entry["remind_at"] = remind_until("1h", now) if remind else None
        active.pop(socket)
        update_popup.write_state(path, state)


def watch_pass(environ=None, now=None):
    env = dict(os.environ if environ is None else environ)
    if (
        env.get("HERDR_ENV") != "1"
        or not env.get("HERDR_SOCKET_PATH")
        or not enabled(env)
    ):
        return
    stamp = time.time() if now is None else now
    with state_lock(env) as path:
        state = update_popup.read_state(path)
        if 0 <= stamp - state.get("checked_at", -POLL_INTERVAL) < POLL_INTERVAL:
            return
        state["checked_at"] = stamp
        update_popup.write_state(path, state)

    home = Path(env.get("HOME") or Path.home())
    codex_home = Path(env.get("CODEX_HOME") or home / ".codex")
    limits = usage_data.collect_limits(home, codex_home, lambda: False, stamp)
    now = time.time() if now is None else now
    with state_lock(env) as path:
        state = update_popup.read_state(path)
        windows = {
            key: entry
            for key, entry in state.get("windows", {}).items()
            if entry["reset"] > now
        }
        state["windows"] = windows
        active = state["active"] = {
            socket: queued
            for socket, queued in state.get("active", {}).items()
            if queued["key"] in windows
        }
        alert = eligible_alert(limits, windows, now)
        if alert is None:
            update_popup.write_state(path, state)
            return
        key = alert["key"]
        previous = windows.get(key)
        windows[key] = {"reset": alert["reset"], "remind_at": None}
        socket = env["HERDR_SOCKET_PATH"]
        prior_alert = active.get(socket)
        active[socket] = alert
        update_popup.write_state(path, state)
        opened = False
        try:
            opened = (
                update_popup.open_if_free(env, configure=configure_popup)
                == update_popup.OPENED
            )
        finally:
            if not opened:
                if previous is None:
                    windows.pop(key)
                else:
                    windows[key] = previous
                if prior_alert is None:
                    active.pop(socket)
                else:
                    active[socket] = prior_alert
                update_popup.write_state(path, state)
