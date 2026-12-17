"""One renderer per Herdr socket."""

import fcntl
import json
import subprocess
import sys
import time

import agent_order
import sidebar_layout
import sidebar_rows
import sidebar_tabbar
from sidebar_states import FRAME_SECONDS, Activity

REFRESH_SECONDS = 1
ORDER_SECONDS = 5
WRITE_BUDGET = 64
SOURCE = agent_order.VIEW["source"]


def patch(target, desired):
    current = {
        k: v for k, v in target.get("tokens", {}).items() if k.startswith("side_")
    }
    return {
        k: desired.get(k)
        for k in current.keys() | desired.keys()
        if current.get(k) != desired.get(k)
    }


class Renderer:
    def __init__(self):
        self.activity = {}
        self.next_order = 0
        self.cursor = 0
        self.next_refresh = 0

    def rows(self, snapshot, groups, options, now):
        tabs = {t["tab_id"]: t["label"] for t in snapshot["tabs"]}
        labels = {p["pane_id"]: p.get("label") for p in snapshot["panes"]}
        live = {}
        icons = {}
        seen = set()
        agents = snapshot["agents"]
        owners = [
            groups.owners.get(a["workspace_id"], a["workspace_id"]) for a in agents
        ]
        for index, agent in enumerate(agents):
            terminal = agent["terminal_id"]
            activity = live[terminal] = self.activity.get(terminal, Activity(now))
            status = activity.update(agent, now, options)
            key = agent["workspace_id"]
            owner = owners[index]
            gap = index + 1 < len(owners) and owners[index + 1] != owner
            first = owner not in seen
            tab = tabs.get(agent["tab_id"])
            row = sidebar_rows.tokens(
                agent,
                groups,
                tab,
                status,
                now,
                options,
                first,
                gap,
                labels.get(agent["pane_id"]),
            )
            seen.add(owner)
            icons.setdefault(key, {k: v for k, v in row.items() if k.endswith("_icon")})
            yield "pane", agent, row
        self.activity = live
        for space in snapshot["workspaces"]:
            yield "workspace", space, icons.get(space["workspace_id"], {})

    def paint(self, rows):
        rows = list(rows)
        if not rows:
            return
        sent = 0
        for _ in rows:
            kind, target, desired = rows[self.cursor % len(rows)]
            self.cursor = (self.cursor + 1) % len(rows)
            changes = patch(target, desired)
            if changes:
                field = kind + "_id"
                agent_order.call(
                    kind + ".report_metadata",
                    source=SOURCE,
                    tokens=changes,
                    **{field: target[field]},
                )
                sent += 1
                if sent >= WRITE_BUDGET:
                    break

    def tick(self, now):
        path = agent_order.order_path()
        if now >= self.next_order:
            agent_order.apply()
            self.next_order = now + ORDER_SECONDS
        snapshot = agent_order.call("session.snapshot")["snapshot"]
        groups = agent_order.Groups(snapshot, json.loads(path.read_text()))
        options = sidebar_rows.settings(groups.options)
        if now >= self.next_refresh:
            sidebar_tabbar.publish(sidebar_tabbar.compose(snapshot["panes"], options))
            self.next_refresh = now + REFRESH_SECONDS
        self.paint(self.rows(snapshot, groups, options, now))
        working = any(item.status == "working" for item in self.activity.values())
        return FRAME_SECONDS if working and options["animate"] else REFRESH_SECONDS


def run():
    renderer = Renderer()
    while True:
        try:
            delay = renderer.tick(time.monotonic())
        except (FileNotFoundError, ConnectionRefusedError):
            return
        except (RuntimeError, OSError, ValueError) as error:
            if "plugin_disabled" in str(error) or "plugin_not_found" in str(error):
                return
            agent_order.atomic_write(
                agent_order.order_path().with_suffix(".error"), str(error)[:1024]
            )
            delay = ORDER_SECONDS
        time.sleep(delay)


def start():
    groups = agent_order.apply()
    if groups is None:
        groups = agent_order.load(agent_order.order_path())
    if sidebar_layout.configure(sidebar_rows.settings(groups.options)):
        agent_order.call("server.reload_config")
    path = agent_order.order_path()
    with path.with_suffix(".renderer").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return
        subprocess.Popen(
            [sys.executable, __file__, "--render"],
            pass_fds=(lock.fileno(),),
            start_new_session=True,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )


if __name__ == "__main__":
    if sys.argv[1:2] == ["--render"]:
        run()
    else:
        start()
