import contextlib
import json
import os
import signal
import sqlite3
import sys
import tempfile
from pathlib import Path
from unittest.mock import patch

from test_support import IsolatedTestCase

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "lib"))

import codex_budget as budget  # noqa: E402

NOW = 1_900_000_000
DAY = 86400


def token_count(used=None, resets_at=None, total=None, window="primary"):
    payload = {"type": "token_count"}
    if total is not None:
        payload["info"] = {"total_token_usage": {"total_tokens": total}}
    if used is not None:
        payload["rate_limits"] = {
            window: {
                "used_percent": used,
                "window_minutes": budget.WEEK_MINUTES,
                "resets_at": resets_at,
            }
        }
    return {"type": "event_msg", "payload": payload}


class CodexBudgetTest(IsolatedTestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def rollout(self, day, name, rows, mtime):
        folder = self.root / "sessions" / day
        folder.mkdir(parents=True, exist_ok=True)
        path = folder / f"rollout-{name}.jsonl"
        path.write_text("".join(json.dumps(row) + "\n" for row in rows))
        os.utime(path, (mtime, mtime))
        return path

    def test_pace_is_the_elapsed_share_of_the_week_plus_the_margin(self):
        found = {"used": 40.0, "resets_at": NOW + 5 * DAY}
        verdict = budget.pace(found, NOW, 10)
        self.assertEqual(verdict.state, "over")
        self.assertAlmostEqual(verdict.allowed, 2 / 7 * 100 + 10)
        self.assertEqual(budget.pace(dict(found, used=38.0), NOW, 10).state, "ok")

    def test_use_equal_to_the_allowed_pace_is_on_pace(self):
        found = {"used": 60.0, "resets_at": NOW + 3.5 * DAY}
        self.assertEqual(budget.pace(found, NOW, 10).state, "ok")

    def test_no_reading_or_a_passed_reset_is_never_over(self):
        self.assertEqual(budget.pace(None, NOW, 0).state, "unknown")
        passed = {"used": 99.0, "resets_at": NOW - 1}
        self.assertEqual(budget.pace(passed, NOW, 0).state, "reset")

    def test_a_later_write_to_an_older_session_keeps_the_highest_use(self):
        day = "2026/11/29"
        rows = [token_count(10, NOW + DAY), token_count(total=5)]
        self.rollout(day, "touched", rows, NOW)
        self.rollout(day, "higher", [token_count(90, NOW + DAY)], NOW - 50)
        self.assertEqual(budget.reading(self.root)["used"], 90.0)

    def test_the_latest_weekly_window_beats_a_higher_use_of_an_earlier_one(self):
        self.rollout("2026/11/28", "old", [token_count(90, NOW + DAY)], NOW - 10)
        self.rollout(
            "2026/11/29",
            "new",
            [token_count(40, NOW + 8 * DAY), token_count(total=5)],
            NOW - 100,
        )
        self.assertEqual(budget.reading(self.root)["used"], 40.0)

    def limit(self, bucket, used, resets_at):
        row = token_count(used, resets_at)
        row["payload"]["rate_limits"]["limit_id"] = bucket
        return row

    def test_another_limit_in_another_file_does_not_hide_the_shared_one(self):
        day = "2026/11/29"
        self.rollout(day, "shared", [self.limit("codex", 90, NOW + DAY)], NOW - 50)
        other = self.limit("codex_bengalfox", 0, NOW + 2 * DAY)
        self.rollout(day, "other", [other], NOW)
        self.assertEqual(budget.reading(self.root)["used"], 90.0)

    def test_a_later_event_of_another_limit_does_not_hide_the_shared_one(self):
        rows = [
            self.limit("codex", 90, NOW + DAY),
            self.limit("codex_bengalfox", 0, NOW + DAY),
        ]
        self.rollout("2026/11/29", "mixed", rows, NOW)
        self.assertEqual(budget.reading(self.root)["used"], 90.0)

    def fail_after(self, seconds):
        def expired(signum, frame):
            raise AssertionError("the read blocked")

        previous = signal.signal(signal.SIGALRM, expired)
        self.addCleanup(signal.signal, signal.SIGALRM, previous)
        self.addCleanup(signal.alarm, 0)
        signal.alarm(seconds)

    def test_named_pipes_are_not_ranked_and_a_healthy_sibling_reads(self):
        day = "2026/11/29"
        path = self.rollout(day, "real", [token_count(86, NOW + DAY)], NOW - 100)
        for n in range(4):
            pipe = path.with_name(f"rollout-pipe{n}.jsonl")
            os.mkfifo(pipe)
            os.utime(pipe, (NOW, NOW))
        self.fail_after(5)
        self.assertEqual(budget.reading(self.root)["used"], 86.0)

    def test_a_named_pipe_swapped_in_after_ranking_does_not_block(self):
        pipe = self.root / "rollout-pipe.jsonl"
        os.mkfifo(pipe)
        self.fail_after(5)
        with self.assertRaisesRegex(OSError, "not a regular file"):
            budget.session_tokens(pipe)

    def test_an_exported_margin_outside_0_to_100_is_refused(self):
        config = self.root / "orchestration.toml"
        config.write_text("")
        env = {"CODEX_HOME": str(self.root), "ORCH_CONFIG": str(config)}
        for value in ("nan", "inf", "-1", "101"):
            with (
                self.subTest(value=value),
                self.assertRaisesRegex(ValueError, "from 0 to 100"),
            ):
                budget.check(dict(env, ORCH_CODEX_BUDGET_MARGIN_PCT=value), NOW)

    def test_the_weekly_window_may_be_the_secondary_one(self):
        rows = [token_count(12, NOW + DAY, window="secondary")]
        self.rollout("2026/11/29", "a", rows, NOW)
        self.assertEqual(budget.reading(self.root)["used"], 12.0)

    def test_only_the_newest_day_folders_are_read(self):
        self.rollout("2026/10/01", "oldest", [token_count(70, NOW + DAY)], NOW)
        for day in ("2026/11/27", "2026/11/28", "2026/11/29"):
            self.rollout(day, day[-2:], [token_count(total=1)], NOW - 50)
        self.assertIsNone(budget.reading(self.root))
        self.assertEqual(len(budget.newest_files(self.root)), 3)

    def test_only_the_newest_files_of_those_day_folders_are_read(self):
        day = "2026/11/29"
        self.rollout(day, "fifth", [token_count(70, NOW + DAY)], NOW - 100)
        newer = [
            self.rollout(day, f"n{age}", [token_count(total=1)], NOW - age)
            for age in range(4)
        ]
        self.assertEqual(budget.newest_files(self.root), newer)
        self.assertIsNone(budget.reading(self.root))

    def test_a_rollout_that_vanishes_does_not_hide_its_siblings(self):
        day = "2026/11/29"
        path = self.rollout(day, "real", [token_count(86, NOW + DAY)], NOW)
        gone = path.with_name("rollout-gone.jsonl")
        with patch.object(Path, "glob", lambda self_, pattern: iter([gone, path])):
            self.assertEqual(budget.newest_files(self.root), [path])

    def nested_rollout(self, rows):
        deep = {"payload": {"type": "token_count", "marker": "too-deep"}}
        return self.rollout("2026/11/29", "deep", [*rows, deep], NOW)

    def refuse_deep_records(self):
        """Some Python versions raise RecursionError for deep nesting; this raises it on every one."""
        real = json.loads

        def loads(text):
            if b"too-deep" in text:
                raise RecursionError("maximum recursion depth exceeded")
            return real(text)

        return patch.object(budget.json, "loads", loads)

    def test_a_too_deeply_nested_record_is_skipped_by_the_weekly_reading(self):
        self.nested_rollout([token_count(40, NOW + DAY)])
        with self.refuse_deep_records():
            self.assertEqual(budget.reading(self.root)["used"], 40.0)

    def test_a_too_deeply_nested_record_is_skipped_by_the_session_total(self):
        path = self.nested_rollout([token_count(total=77)])
        with self.refuse_deep_records():
            self.assertEqual(budget.session_tokens(path), 77)

    def test_a_margin_of_100_never_refuses(self):
        found = {"used": 110.0, "resets_at": NOW + 7 * DAY - 1}
        self.assertEqual(budget.pace(found, NOW, 100).state, "ok")
        self.assertEqual(budget.pace(found, NOW, 99).state, "over")

    def test_only_the_tail_of_a_file_is_read(self):
        filler = {"type": "filler", "payload": "x" * budget.TAIL_BYTES}
        rows = [token_count(70, NOW + DAY), filler]
        self.rollout("2026/11/29", "long", rows, NOW)
        self.assertIsNone(budget.reading(self.root))

    def test_a_record_that_starts_exactly_at_the_cutoff_is_kept(self):
        record = json.dumps(token_count(86, NOW + DAY)) + "\n"
        filler = "x" * (262144 - len(record) - 1) + "\n"
        path = self.rollout("2026/11/29", "edge", [], NOW)
        path.write_text("earlier\n" + record + filler)
        self.assertEqual(budget.reading(self.root)["used"], 86.0)

    def test_an_append_during_the_read_cannot_pass_the_read_cap(self):
        path = self.rollout("2026/11/29", "grow", [], NOW)
        path.write_text("y" * 300000 + "\n")
        consumed = []

        class Growing:
            def __init__(self, stream):
                self.stream = stream

            def __enter__(self):
                return self

            def __exit__(self, *exc):
                self.stream.close()

            def __getattr__(self, name):
                return getattr(self.stream, name)

            def seek(self, offset, whence=0):
                position = self.stream.seek(offset, whence)
                if whence == 0:
                    with real_open(path, "ab") as writer:
                        writer.write(b"z" * 600000)
                return position

            def read(self, *size):
                data = self.stream.read(*size)
                consumed.append(len(data))
                return data

            def readline(self, *size):
                data = self.stream.readline(*size)
                consumed.append(len(data))
                return data

        real_open = open
        with patch.object(
            budget, "open", lambda *a, **k: Growing(real_open(*a, **k)), create=True
        ):
            budget.tail_lines(path)
        self.assertLessEqual(sum(consumed), 262144 + 1)

    def test_unusable_numbers_are_skipped(self):
        good = token_count(40, NOW + DAY)
        for used, resets in (
            (float("nan"), NOW + DAY),
            (float("-inf"), NOW + DAY),
            (-1.0, NOW + DAY),
            (10**400, NOW + DAY),
            (50.0, 1e100),
            (50.0, float("nan")),
        ):
            with self.subTest(used=str(used)[:12], resets=resets):
                self.rollout(
                    "2026/11/29", "bad", [good, token_count(used, resets)], NOW
                )
                self.assertEqual(budget.reading(self.root)["used"], 40.0)

    def test_unusable_token_totals_read_as_unknown(self):
        for total in (float("inf"), float("nan"), -1, 1.5, 10**400):
            with self.subTest(total=str(total)[:12]):
                path = self.rollout("2026/11/29", "t", [token_count(total=total)], NOW)
                self.assertIsNone(budget.session_tokens(path))

    def store(self, rows, number=1):
        path = self.root / f"state_{number}.sqlite"
        with contextlib.closing(sqlite3.connect(path)) as db:
            db.execute("CREATE TABLE threads (id TEXT, rollout_path TEXT)")
            db.executemany("INSERT INTO threads VALUES (?, ?)", rows)
            db.commit()

    def test_a_relative_store_root_finds_the_session(self):
        path = self.rollout("2026/11/29", "s1", [token_count(total=77)], NOW)
        self.store([("s1", str(path))])
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(self.root.parent)
        self.assertEqual(budget.worker_tokens(Path(self.root.name), "s1"), 77)

    def test_a_null_rollout_path_reads_as_unknown(self):
        self.store([("s1", None)])
        self.assertIsNone(budget.worker_tokens(self.root, "s1"))

    def test_session_tokens_include_cached_input_from_the_last_count(self):
        last = token_count(total=900)
        last["payload"]["info"]["total_token_usage"].update(
            input_tokens=850, cached_input_tokens=800, output_tokens=50
        )
        path = self.rollout("2026/11/29", "s", [token_count(total=10), last], NOW)
        self.assertEqual(budget.session_tokens(path), 900)

    def test_worker_tokens_find_the_rollout_through_the_newest_state_store(self):
        path = self.rollout("2026/11/29", "s1", [token_count(total=77)], NOW)
        outside = self.root / "elsewhere.jsonl"
        outside.write_text(json.dumps(token_count(total=5)) + "\n")
        for n, rows in ((1, []), (5, [("s1", str(path)), ("s2", str(outside))])):
            self.store(rows, n)
        self.assertEqual(budget.worker_tokens(self.root, "s1"), 77)
        self.assertIsNone(budget.worker_tokens(self.root, "s2"))
        self.assertIsNone(budget.worker_tokens(self.root, "missing"))

    def test_check_reads_the_margin_setting(self):
        self.rollout("2026/11/29", "a", [token_count(22, NOW + 6 * DAY)], NOW)
        config = self.root / "orchestration.toml"
        config.write_text("[budget]\ncodex_margin_pct = 5\n")
        env = {"HOME": str(self.root), "CODEX_HOME": str(self.root)}
        self.assertEqual(
            budget.check(dict(env, ORCH_CONFIG=str(config)), NOW).state, "over"
        )
        config.write_text("")
        self.assertEqual(
            budget.check(dict(env, ORCH_CONFIG=str(config)), NOW).state, "ok"
        )
