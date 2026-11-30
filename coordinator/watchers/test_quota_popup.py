import json
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from test_support import IsolatedTestCase

import quota_popup
from usage_data import FIVE_HOURS, WEEK, Window

NOW = 1_800_000_000


class QuotaPopupTest(IsolatedTestCase):
    def setUp(self):
        home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        config = home / "orchestration.toml"
        config.touch()
        self.env = {
            "HOME": str(home),
            "ORCH_CONFIG": str(config),
            "HERDR_ENV": "1",
            "HERDR_SOCKET_PATH": str(home / "herdr.sock"),
        }
        self.collect = self.enterContext(
            patch.object(quota_popup.usage_data, "collect_limits")
        )
        self.open = self.enterContext(
            patch.object(
                quota_popup.update_popup,
                "open_if_free",
                return_value=quota_popup.update_popup.OPENED,
            )
        )

    def check(self, windows, now=NOW):
        self.collect.return_value = windows
        launches = self.open.call_count
        quota_popup.watch_pass(self.env, now=now)
        if self.open.call_count > launches:
            alert = quota_popup.current_alert(self.env)
            self.assertTrue(quota_popup.claim_alert(self.env, alert, now=now))

    def test_pace_that_lasts_until_reset_stays_quiet(self):
        window = Window("Weekly", 80, NOW + WEEK / 5, WEEK, NOW)
        self.check({"claude": [window]})
        self.open.assert_not_called()

    def test_exactly_25_percent_left_stays_quiet(self):
        window = Window("5-hour", 75, NOW + FIVE_HOURS / 2, FIVE_HOURS, NOW)
        self.check({"codex": [window]})
        self.open.assert_not_called()

    def test_ignored_window_stays_quiet_and_new_window_opens(self):
        window = Window("5-hour", 85, NOW + 7200, FIVE_HOURS, NOW)
        windows = {"gemini": [window]}
        self.check(windows)
        quota_popup.respond(
            self.env, quota_popup.current_alert(self.env), "dismiss", now=NOW
        )
        equivalent = replace(
            window, duration=float(window.duration), reset=float(window.reset)
        )
        self.check({"gemini": [equivalent]}, NOW + quota_popup.POLL_INTERVAL)
        self.open.assert_called_once()
        later = NOW + FIVE_HOURS
        self.check(
            {"gemini": [Window("5-hour", 85, later + 7200, FIVE_HOURS, later)]},
            later,
        )
        self.assertEqual(self.open.call_count, 2)

    def test_remind_reopens_at_one_hour(self):
        window = Window("Weekly", 85, NOW + 86400 * 2, WEEK, NOW)
        windows = {"codex": [window]}
        self.check(windows)
        quota_popup.respond(
            self.env, quota_popup.current_alert(self.env), "remind", now=NOW
        )
        with patch.object(quota_popup, "POLL_INTERVAL", 1):
            self.check(windows, NOW + 3599)
            self.open.assert_called_once()
            self.check(windows, NOW + 3600)
            self.assertEqual(self.open.call_count, 2)

    def test_setting_off_skips_provider_probes(self):
        Path(self.env["ORCH_CONFIG"]).write_text("[herdr]\nquota_popup = false\n")
        self.check({"claude": [Window("Weekly", 90, NOW + WEEK / 2, WEEK, NOW)]})
        self.collect.assert_not_called()
        self.open.assert_not_called()

    def test_window_can_retry_if_no_pane_claimed_the_alert(self):
        window = Window("5-hour", 85, NOW + 7200, FIVE_HOURS, NOW)
        self.collect.return_value = {"claude": [window]}
        quota_popup.watch_pass(self.env, now=NOW)
        self.open.assert_called_once()
        self.check(self.collect.return_value, NOW + quota_popup.POLL_INTERVAL)
        self.assertEqual(self.open.call_count, 2)

    def test_suggests_the_enabled_family_with_most_headroom(self):
        self.env["ORCH_PROVIDERS"] = "claude,codex,gemini"
        reset = NOW + 7200
        self.check(
            {
                "claude": [Window("5-hour", 85, reset, FIVE_HOURS, NOW)],
                "codex": [
                    Window("5-hour", 40, reset, FIVE_HOURS, NOW),
                    Window("Weekly", 10, reset, WEEK, NOW),
                ],
                "gemini": [Window("Weekly", 25, reset, WEEK, NOW)],
            }
        )
        self.assertEqual(quota_popup.current_alert(self.env)["suggestion"], "gemini")

    def test_suggestion_omits_disabled_and_exhausted_families(self):
        self.env["ORCH_PROVIDERS"] = "claude,codex"
        reset = NOW + 7200
        self.check(
            {
                "claude": [Window("5-hour", 85, reset, FIVE_HOURS, NOW)],
                "codex": [Window("Weekly", 100, reset, WEEK, NOW)],
                "gemini": [Window("Weekly", 10, reset, WEEK, NOW)],
            }
        )
        self.assertIsNone(quota_popup.current_alert(self.env)["suggestion"])

    def test_apply_persists_source_family_until_its_reset(self):
        reset = NOW + 7200
        self.check(
            {
                "claude": [Window("5-hour", 85, reset, FIVE_HOURS, NOW)],
                "codex": [Window("Weekly", 20, reset, WEEK, NOW)],
            }
        )
        alert = quota_popup.current_alert(self.env)
        quota_popup.respond(self.env, alert, "apply", now=NOW)
        preference = quota_popup.orch_settings.worker_preference
        self.assertEqual(preference(self.env, reset - 1), ("claude", reset))
        self.assertIsNone(preference(self.env, reset))
        self.assertEqual(Path(self.env["ORCH_CONFIG"]).read_text(), "")

    def test_orch_settings_prints_empty_values_for_an_expired_preference(self):
        path = quota_popup.state_path(self.env)
        path.parent.mkdir(parents=True)
        path.write_text(
            json.dumps({"worker_preference": {"avoid": "codex", "until": 1}})
        )
        cli = Path(quota_popup.orch_settings.__file__)
        result = subprocess.check_output(
            [sys.executable, "-I", str(cli), "print", self.env["ORCH_CONFIG"]],
            env=self.env,
            text=True,
        )
        settings = dict(line.split("=", 1) for line in result.splitlines())
        self.assertEqual(settings["ORCH_WORKER_AVOID"], "")
        self.assertEqual(settings["ORCH_WORKER_AVOID_UNTIL"], "")

    def test_poll_clock_is_sampled_after_acquiring_state_lock(self):
        clock = NOW
        state_lock = quota_popup.state_lock
        self.collect.return_value = {}

        @contextmanager
        def lock_after_another_pass(env):
            nonlocal clock
            with state_lock(env) as path:
                if clock == NOW:
                    clock += 1
                    quota_popup.update_popup.write_state(path, {"checked_at": clock})
                yield path

        with (
            patch.object(quota_popup.time, "time", side_effect=lambda: clock),
            patch.object(quota_popup, "state_lock", lock_after_another_pass),
        ):
            quota_popup.watch_pass(self.env)
        self.collect.assert_not_called()
