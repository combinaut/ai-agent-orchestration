import ast
import contextlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader
from pathlib import Path
from unittest.mock import patch

from test_support import IsolatedTestCase

SCRIPT = Path(__file__).resolve().parents[2] / "orch-usage"
_loader = SourceFileLoader("orch_usage", str(SCRIPT))
orch_usage = module_from_spec(spec_from_loader("orch_usage", _loader))
_loader.exec_module(orch_usage)

import orch_settings  # noqa: E402

NOW = 1_900_000_000
HEADER = (
    "closed_at\towner\tworkspace_label\tagent_name\tpane\tsession_id\tmodel\tcost_usd\n"
)


class WeeklyTests(IsolatedTestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)

    def usage(self, name, data, age_s):
        path = self.dir / f"{name}.usage"
        path.write_text(json.dumps(data))
        os.utime(path, (NOW - age_s, NOW - age_s))

    def test_reading_older_than_six_hours_is_unknown(self):
        self.usage(
            "a", {"seven_day_pct": 55, "seven_day_resets_at": NOW + 3600}, 6 * 3600 + 1
        )
        self.assertEqual(orch_usage.weekly(self.dir, NOW), "weekly: unknown")

    def test_no_files_is_unknown(self):
        self.assertEqual(orch_usage.weekly(self.dir, NOW), "weekly: unknown")

    def test_passed_reset_is_unknown_and_names_the_time(self):
        self.usage("a", {"seven_day_pct": 90, "seven_day_resets_at": NOW - 5}, 60)
        line = orch_usage.weekly(self.dir, NOW)
        self.assertTrue(line.startswith("weekly: unknown (window reset at "), line)
        self.assertNotIn("90", line)

    def test_latest_window_wins_and_max_pct_among_its_files(self):
        win = NOW + 3600
        self.usage("active", {"seven_day_pct": 48, "seven_day_resets_at": win}, 600)
        self.usage("idle", {"seven_day_pct": 40, "seven_day_resets_at": win}, 30)
        self.usage(
            "nextwin", {"seven_day_pct": 3, "seven_day_resets_at": win + 7200}, 900
        )
        self.usage(
            "stale", {"seven_day_pct": 99, "seven_day_resets_at": win + 7200}, 7 * 3600
        )
        line = orch_usage.weekly(self.dir, NOW)
        self.assertEqual(line.split(" resets ")[0], "weekly: 3%")
        self.assertTrue(line.endswith("(reading 15m old)"), line)

    def test_max_pct_reports_the_age_of_the_file_that_gave_it(self):
        win = NOW + 3600
        self.usage("active", {"seven_day_pct": 48, "seven_day_resets_at": win}, 600)
        self.usage("idle", {"seven_day_pct": 40, "seven_day_resets_at": win}, 30)
        line = orch_usage.weekly(self.dir, NOW)
        self.assertTrue(line.startswith("weekly: 48% resets "), line)
        self.assertTrue(line.endswith("(reading 10m old)"), line)

    def test_missing_pct_is_unknown_never_zero(self):
        self.usage("a", {"model": "m", "cost_usd": 1}, 60)
        line = orch_usage.weekly(self.dir, NOW)
        self.assertEqual(line, "weekly: unknown")
        self.assertNotIn("0%", line)


class LedgerTests(IsolatedTestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.path = Path(self.tmp.name) / "usage-ledger.tsv"

    def write(self, *rows):
        self.path.write_text(HEADER + "".join("\t".join(r) + "\n" for r in rows))

    def row(self, label, session, cost):
        return (
            "2026-10-24T10:00:00+02:00",
            "wA",
            label,
            "n",
            "wW:p1",
            session,
            "m",
            cost,
        )

    def test_resumed_session_counts_once_with_its_last_line(self):
        self.write(self.row("alpha", "s1", "1.00"), self.row("alpha", "s1", "2.50"))
        self.assertEqual(orch_usage.ledger_lines(self.path), ["alpha: 1 session $2.50"])

    def test_labels_sum_and_sort_highest_first(self):
        self.write(
            self.row("small", "s1", "0.50"),
            self.row("big", "s2", "3.00"),
            self.row("big", "s3", "4.00"),
            self.row("mid", "s4", "5.00"),
        )
        self.assertEqual(
            orch_usage.ledger_lines(self.path),
            ["big: 2 sessions $7.00", "mid: 1 session $5.00", "small: 1 session $0.50"],
        )

    def test_unknown_cost_is_counted_not_added(self):
        self.write(self.row("alpha", "s1", ""), self.row("alpha", "s2", "1.00"))
        self.assertEqual(
            orch_usage.ledger_lines(self.path),
            ["alpha: 2 sessions $1.00 (1 without cost)"],
        )

    def test_cell_starting_with_a_quote_does_not_swallow_later_rows(self):
        self.write(
            self.row('"quoted', "s1", "1.00"),
            self.row("beta", "s2", "2.00"),
            self.row("gamma", "s3", "3.00"),
        )
        self.assertEqual(
            orch_usage.ledger_lines(self.path),
            [
                "gamma: 1 session $3.00",
                "beta: 1 session $2.00",
                '"quoted: 1 session $1.00',
            ],
        )

    def test_a_second_header_row_is_not_data(self):
        self.path.write_text(
            HEADER + HEADER + "\t".join(self.row("alpha", "s1", "1.00")) + "\n"
        )
        self.assertEqual(orch_usage.ledger_lines(self.path), ["alpha: 1 session $1.00"])

    def test_invalid_utf8_does_not_raise(self):
        self.path.write_bytes(
            HEADER.encode()
            + "\t".join(self.row("alpha", "s1", "1.00")).encode()
            + b"\xff\xfe\n"
        )
        self.assertEqual(orch_usage.ledger_lines(self.path)[0][:6], "alpha:")

    def test_non_finite_cost_counts_as_unknown(self):
        self.write(
            self.row("alpha", "s1", "nan"),
            self.row("alpha", "s2", "inf"),
            self.row("alpha", "s3", "2.00"),
        )
        self.assertEqual(
            orch_usage.ledger_lines(self.path),
            ["alpha: 3 sessions $2.00 (2 without cost)"],
        )

    def test_missing_ledger(self):
        self.assertEqual(orch_usage.ledger_lines(self.path), ["ledger: none yet"])


class CodexWeeklyTests(IsolatedTestCase):
    def test_the_codex_line_shows_use_and_pace(self):
        with tempfile.TemporaryDirectory() as home:
            folder = Path(home) / "sessions/2026/11/29"
            folder.mkdir(parents=True)
            window = {"used_percent": 30, "window_minutes": 10080, "resets_at": NOW}
            row = {
                "type": "event_msg",
                "payload": {"type": "token_count", "rate_limits": {"primary": window}},
            }
            (folder / "rollout-a.jsonl").write_text(json.dumps(row) + "\n")
            config = Path(home) / "orchestration.toml"
            config.write_text("")
            env = {
                "HOME": home,
                "CODEX_HOME": home,
                "ORCH_CONFIG": str(config),
                "ORCH_CODEX_BUDGET_MARGIN_PCT": "10",
            }
            with (
                patch.dict(os.environ, env),
                patch.object(
                    orch_usage.codex_budget.time, "time", return_value=NOW - 3.5 * 86400
                ),
            ):
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    orch_usage.main()
        line = out.getvalue().splitlines()[1]
        self.assertTrue(
            line.startswith(
                "codex weekly: 30% used, pace allows 60% (on pace), resets "
            ),
            line,
        )

    def test_an_unusable_exported_margin_is_not_shown_as_a_pace(self):
        with tempfile.TemporaryDirectory() as home:
            config = Path(home) / "orchestration.toml"
            config.write_text("")
            env = {
                "CODEX_HOME": home,
                "ORCH_CONFIG": str(config),
                "ORCH_CODEX_BUDGET_MARGIN_PCT": "nan",
            }
            with patch.dict(os.environ, env):
                line = orch_usage.codex_weekly()
        self.assertIn("from 0 to 100", line)

    def test_an_unreadable_settings_file_names_the_reason(self):
        error = orch_settings.ConfigError("needs Python 3.11")
        with patch.object(orch_usage.codex_budget, "check", side_effect=error):
            self.assertIn("needs Python 3.11", orch_usage.codex_weekly())


class LoaderPythonTests(IsolatedTestCase):
    def run_loader(self, version, returncode=0):
        found = subprocess.CompletedProcess([], returncode, "/opt/new/python3", "")
        with (
            patch.object(orch_usage.subprocess, "run", return_value=found),
            patch.object(orch_usage.os, "execv") as execv,
        ):
            orch_usage.use_loader_python(version)
        return execv

    def test_an_old_python_reruns_under_the_loader_python(self):
        execv = self.run_loader((3, 9))
        self.assertEqual(execv.call_args.args[0], "/opt/new/python3")

    def test_a_stalled_or_unrunnable_probe_stays(self):
        for error in (subprocess.TimeoutExpired("bash", 30), OSError("no bash")):
            with (
                patch.object(orch_usage.subprocess, "run", side_effect=error),
                patch.object(orch_usage.os, "execv") as execv,
            ):
                orch_usage.use_loader_python((3, 9))
            execv.assert_not_called()

    def test_a_stale_loader_cache_is_ignored(self):
        def probe(command, **options):
            env = options.get("env", os.environ)
            found = env.get("ORCH_LOADER_PYTHON", "/opt/new/python3")
            return subprocess.CompletedProcess(command, 0, found, "")

        with (
            patch.dict(os.environ, {"ORCH_LOADER_PYTHON": "/stale/python3"}),
            patch.object(orch_usage.subprocess, "run", side_effect=probe),
            patch.object(orch_usage.os, "execv") as execv,
        ):
            orch_usage.use_loader_python((3, 9))
        self.assertEqual(execv.call_args.args[0], "/opt/new/python3")

    def test_a_failed_exec_stays(self):
        found = subprocess.CompletedProcess([], 0, "/nonexistent/python3", "")
        with patch.object(orch_usage.subprocess, "run", return_value=found):
            orch_usage.use_loader_python((3, 9))

    def test_the_startup_imports_parse_on_python_3_7(self):
        for name in ("orch-usage", "lib/codex_budget.py"):
            with self.subTest(name=name):
                source = (orch_usage.ROOT / name).read_text()
                ast.parse(source, feature_version=(3, 7))
        code = (
            "import builtins, runpy, sys\n"
            "real = builtins.__import__\n"
            "def fake(name, *a, **k):\n"
            "    if name == 'orch_settings': raise SyntaxError('too old')\n"
            "    return real(name, *a, **k)\n"
            "builtins.__import__ = fake\n"
            "usage = runpy.run_path(sys.argv[1])\n"
            "usage['main']()\n"
        )
        with tempfile.TemporaryDirectory() as home:
            done = subprocess.run(
                [sys.executable, "-c", code, str(orch_usage.ROOT / "orch-usage")],
                env=dict(os.environ, HOME=home, CODEX_HOME=home),
                capture_output=True,
                text=True,
                timeout=30,
            )
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("codex weekly: unknown", done.stdout)
        self.assertIn("ledger: none yet", done.stdout)

    def test_a_new_python_or_no_loader_python_stays(self):
        self.run_loader((3, 11)).assert_not_called()
        self.run_loader((3, 9), returncode=2).assert_not_called()


if __name__ == "__main__":
    unittest.main()
