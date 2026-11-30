import importlib.util
import io
import os
import sqlite3
import time
from concurrent.futures import Future
from contextlib import closing
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from test_support import IsolatedTestCase

from reminder_picker import SGR

spec = importlib.util.spec_from_file_location(
    "usage_view", Path(__file__).resolve().parents[1] / "usage-view.py"
)
view = importlib.util.module_from_spec(spec)
spec.loader.exec_module(view)
data = view.data


class UsageViewTest(IsolatedTestCase):
    def test_linear_pace(self):
        window = data.Window("Weekly", 50, 1800, 3600, 0)
        self.assertEqual(view.pace(window, 0), ("tight", 1800))
        self.assertEqual(view.pace(window, 300), ("tight", 1500))
        self.assertEqual(
            view.pace(data.Window("Weekly", 75, 1800, 3600, 0), 0), ("short", 600)
        )
        self.assertEqual(
            view.pace(data.Window("Weekly", 20, 1800, 3600, 0), 0), ("good", 7200)
        )

    def test_missing_or_reset_data_is_unknown(self):
        self.assertEqual(view.pace(data.Window("Weekly"), 0), ("unknown", None))
        self.assertIn(
            "unknown",
            " ".join(view.limit_lines(data.Window("Weekly"), 0, "codex", False)),
        )
        self.assertIn(
            "unknown",
            " ".join(
                view.limit_lines(data.Window("Weekly", 20, 1, 10, 0), 2, "codex", False)
            ),
        )

    def test_short_bar_and_no_color(self):
        window = data.Window("Weekly", 75, 1800, 3600, 0)
        colored = " ".join(view.limit_lines(window, 0, "codex", True))
        plain = " ".join(view.limit_lines(window, 0, "codex", False))
        self.assertIn(view.PALETTE["short"] + "▎", colored)
        self.assertIn(view.PALETTE["codex"] + "█", colored)
        self.assertEqual(SGR.sub("", colored), plain)
        self.assertIn("runs out in", plain)

    def test_keys_refresh_and_close(self):
        calls = []
        out = io.StringIO()

        def refresh():
            calls.append(True)
            result = Future()
            result.set_result(data.Snapshot())
            return result

        app = view.App(
            out, refresh, lambda: os.terminal_size((80, 30)), {"NO_COLOR": "1"}
        )
        app.tick()
        self.assertEqual(len(calls), 1)
        self.assertFalse(SGR.search(out.getvalue()))
        app.feed("\x1b[D")
        self.assertEqual(app.tab, 3)
        app.feed("\x1b[C")
        self.assertEqual(app.tab, 0)
        app.feed("3")
        self.assertEqual(app.tab, 2)
        app.feed("r")
        app.tick()
        self.assertEqual(len(calls), 2)
        app.feed("\x1b")
        app.lone_escape()
        self.assertTrue(app.closing)

    def test_pending_refresh_does_not_queue_another_probe(self):
        pending = Future()
        calls = []

        def refresh():
            calls.append(True)
            return pending

        app = view.App(
            io.StringIO(),
            refresh,
            lambda: os.terminal_size((30, 10)),
            {"NO_COLOR": "1"},
        )
        app.tick()
        app.feed("rrrr2")
        app.tick()
        self.assertEqual(len(calls), 1)
        self.assertEqual(app.tab, 1)
        app.feed("q")
        self.assertTrue(app.closing)

    def test_gemini_uses_measured_windows_and_leaves_missing_reset_unknown(self):
        groups = [
            {
                "name": "Gemini Models",
                "buckets": [
                    {
                        "window": "5h",
                        "remaining_fraction": 0.75,
                        "reset_time": "2030-01-01T00:00:00Z",
                    },
                    {"window": "weekly", "remaining_fraction": "0.5"},
                ],
            },
            {
                "name": "Claude and GPT models",
                "buckets": [
                    {
                        "window": "weekly",
                        "remaining_fraction": 1,
                        "reset_time": "1970-01-01T00:00:00Z",
                    }
                ],
            },
        ]
        report = {
            "status": "SUCCESS",
            "command": {"name": "usage", "data": {"groups": groups}},
        }
        five, weekly, other = data.gemini_windows(report, 30)
        self.assertEqual(
            (five.label, five.used, five.reset), ("5-hour", 25, 1_893_456_000)
        )
        self.assertIsNone(weekly.used)
        self.assertIsNone(weekly.reset)
        self.assertEqual(
            (other.label, other.used, other.reset),
            ("Claude and GPT models Weekly", 0, None),
        )
        self.assertEqual(
            data.gemini_windows({"status": "ERROR", "command": report["command"]}, 30),
            [],
        )

    def test_codex_prefers_live_weekly_and_falls_back_on_failure(self):
        live = {
            "rateLimits": {
                "primary": {
                    "usedPercent": 18,
                    "windowDurationMins": 10080,
                    "resetsAt": 500,
                }
            }
        }
        fallback = [data.Window("Weekly", 24, 500, data.WEEK, 99)]
        with (
            patch.object(data.time, "time", return_value=100),
            patch.object(data, "codex_rpc", side_effect=[live, {}]),
            patch.object(data, "rollout_limits", return_value=fallback) as rollout,
        ):
            result = data.codex_limits(Path("."), lambda: False)
            self.assertEqual(result, [data.Window("Weekly", 18, 500, data.WEEK, 100)])
            rollout.assert_not_called()
            self.assertEqual(data.codex_limits(Path("."), lambda: False), fallback)
            rollout.assert_called_once()

    def test_probe_output_is_capped(self):
        fd, writer = os.pipe()
        os.write(writer, b"0123456789")
        os.close(writer)
        with os.fdopen(fd, "rb") as stream, patch.object(data, "OUTPUT_MAX", 8):
            with self.assertRaisesRegex(ValueError, "exceeded"):
                list(
                    data.read_chunks(
                        SimpleNamespace(stdout=stream),
                        time.monotonic() + 1,
                        lambda: False,
                    )
                )

    def test_gemini_worker_reads_model_and_context_tokens(self):
        from usage_workers import gemini_worker

        session = "11111111-1111-4111-8111-111111111111"
        home = Path.home()
        store = home / ".gemini/antigravity-cli/conversations"
        store.mkdir(parents=True)
        model = b"\x9a\x01\x04neon"
        context = b"\x4a\x04\x52\x02\x08\x2a"
        blob = b"\x0a\x0d" + model + context
        with closing(sqlite3.connect(store / f"{session}.db")) as db:
            db.execute("CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB)")
            db.execute("INSERT INTO gen_metadata VALUES (1, ?)", (blob,))
            db.commit()
        result = gemini_worker(home, session, None, time.monotonic() + 1)
        self.assertEqual(result, ("neon", 42))
