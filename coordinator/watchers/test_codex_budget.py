import json
import os
import sqlite3
import sys
import tempfile
from pathlib import Path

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

    def test_the_newest_file_with_a_weekly_window_wins(self):
        self.rollout("2026/11/28", "old", [token_count(90, NOW + DAY)], NOW - 100)
        self.rollout(
            "2026/11/29",
            "new",
            [token_count(40, NOW + DAY), token_count(total=5)],
            NOW - 10,
        )
        self.assertEqual(budget.reading(self.root)["used"], 40.0)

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
            for age in range(budget.FILES)
        ]
        self.assertEqual(budget.newest_files(self.root), newer)
        self.assertIsNone(budget.reading(self.root))

    def test_only_the_tail_of_a_file_is_read(self):
        filler = {"type": "filler", "payload": "x" * budget.TAIL_BYTES}
        rows = [token_count(70, NOW + DAY), filler]
        self.rollout("2026/11/29", "long", rows, NOW)
        self.assertIsNone(budget.reading(self.root))

    def test_session_tokens_include_cached_input_from_the_last_count(self):
        path = self.rollout(
            "2026/11/29", "s", [token_count(total=10), token_count(total=900)], NOW
        )
        self.assertEqual(budget.session_tokens(path), 900)

    def test_worker_tokens_find_the_rollout_through_the_newest_state_store(self):
        path = self.rollout("2026/11/29", "s1", [token_count(total=77)], NOW)
        outside = self.root / "elsewhere.jsonl"
        outside.write_text(json.dumps(token_count(total=5)) + "\n")
        for n, rows in ((1, []), (5, [("s1", str(path)), ("s2", str(outside))])):
            db = sqlite3.connect(self.root / f"state_{n}.sqlite")
            db.execute("CREATE TABLE threads (id TEXT, rollout_path TEXT)")
            db.executemany("INSERT INTO threads VALUES (?, ?)", rows)
            db.commit()
            db.close()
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
