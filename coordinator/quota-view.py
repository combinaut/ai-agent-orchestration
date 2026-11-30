#!/usr/bin/env python3
"""Show the current quota alert in a Herdr popup."""

import os
import re
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "watchers"))
sys.path.insert(0, str(ROOT.parent / "lib"))

import popup_terminal  # noqa: E402
import quota_popup  # noqa: E402
from reminder_picker import button_rows, wrap  # noqa: E402
from usage_data import PROVIDERS, duration  # noqa: E402

BUTTONS = (("r", "remind", "Remind in 1 hour"), ("i", "dismiss", "Ignore"))
MOUSE = re.compile(r"\x1b\[<0;(\d+);(\d+)M")


class App:
    def __init__(self, out, size, alert, respond):
        self.out, self.size, self.alert, self.respond = out, size, alert, respond
        self.buf = ""
        self.closing = False
        self.previous = None
        self.hits = []

    def tick(self):
        width, height = self.size()
        width, height = width or 80, height or 24
        now = time.time()
        alert = self.alert
        if now >= alert["reset"]:
            self.closing = True
            return
        label = "".join(char for char in alert["label"] if char.isprintable())
        rows = [
            *wrap(
                f"{PROVIDERS[alert['provider']]} · {label} · {alert['left']:.1f}% left",
                width,
            ),
            "",
        ]
        remaining = alert["remaining"] - (now - alert["at"])
        projection = (
            f"At this pace, runs out in {duration(remaining)}."
            if remaining > 0
            else "At this pace, already out."
        )
        rows.extend(
            wrap(f"{projection} Resets in {duration(alert['reset'] - now)}.", width)
        )
        rows.append("")
        controls, spans = button_rows(width, True, True, BUTTONS)
        rows = rows[: max(0, height - len(controls))]
        self.hits = [
            (len(rows) + row + 1, first, last, action)
            for row, first, last, action in spans
            if len(rows) + row < height
        ]
        frame = "\033[H\033[2J" + "\r\n".join(
            popup_terminal.fit(row, width) for row in (rows + controls)[:height]
        )
        if frame != self.previous:
            self.out.write(frame)
            self.out.flush()
            self.previous = frame

    def choose(self, action):
        self.respond(action == "remind")
        self.closing = True

    def feed(self, text):
        keys, self.buf = popup_terminal.split_input(self.buf + text)
        for key in keys:
            if key in ("i", "\x03", *popup_terminal.ESCAPES):
                self.choose("dismiss")
            elif key == "r":
                self.choose("remind")
            elif match := MOUSE.fullmatch(key):
                x, y = map(int, match.groups())
                for row, first, last, action in self.hits:
                    if row == y and first <= x <= last:
                        self.choose(action)
                        break
            if self.closing:
                return

    def lone_escape(self):
        if self.buf == "\x1b":
            self.choose("dismiss")


def stop(*_):
    sys.exit(143)


def main():
    env = dict(os.environ)
    alert = quota_popup.current_alert(env)
    if not alert or alert["reset"] <= time.time():
        return
    quota_popup.configure_popup()

    def make_app(out):
        app = App(
            out,
            os.get_terminal_size,
            alert,
            lambda remind: quota_popup.respond(env, alert, remind),
        )
        app.closing = not quota_popup.claim_alert(env, alert)
        return app

    popup_terminal.serve(make_app, "--popup" in sys.argv[1:], stop)


if __name__ == "__main__":
    main()
