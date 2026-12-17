import tomllib
from unittest.mock import patch

from test_support import IsolatedTestCase

import agent_order
import sidebar
import sidebar_layout
import sidebar_rows
import sidebar_states
import sidebar_tabbar
from test_agent_order import snapshot


class SidebarTest(IsolatedTestCase):
    def setUp(self):
        self.options = sidebar_rows.settings({})

    def test_lifecycle_and_idle_tiers(self):
        activity = sidebar_states.Activity(0)

        def observe(status, now, focused=False):
            return activity.update(
                dict(agent_status=status, focused=focused), now, self.options
            )

        self.assertEqual(observe("working", 1), "working")
        self.assertEqual(observe("idle", 2), "working")
        self.assertEqual(observe("idle", 4), "done")
        self.assertEqual(observe("idle", 42), "done")
        self.assertEqual(observe("idle", 45, True), "fresh")
        self.assertEqual(observe("idle", 2000), "idle")
        self.assertEqual(observe("idle", 40000), "stale")
        self.assertEqual(observe("blocked", 40001), "blocked")
        self.assertEqual(observe("idle", 40002), "blocked")
        self.assertEqual(observe("working", 40003), "working")

    def test_layout_keeps_user_keys_and_manual_theme(self):
        user = '[ui]\nsidebar_width = 40\n[theme]\nname = "custom"\n[[keys.command]]\nkey = "prefix+a"\ncommand = "self"\n'
        first = sidebar_layout.render(user, "System")
        self.assertEqual(sidebar_layout.render(first, "System"), first)
        self.assertEqual(sidebar_layout.strip_blocks(first), user)
        self.assertEqual(tomllib.loads(first)["theme"], {"name": "custom"})
        self.assertEqual(
            tomllib.loads(sidebar_layout.render("", "System"))["theme"]["auto_switch"],
            True,
        )

    def test_completion_between_frames_and_seen_tick(self):
        state = sidebar_states.Activity(0)
        agent = dict(agent_status="idle", completion_seq=2)
        self.assertEqual(state.update(agent, 1, self.options), "done")
        self.assertEqual(
            state.update(dict(agent, focused=True), 2, self.options), "fresh"
        )
        self.assertEqual(state.update(agent, 3, self.options), "fresh")

    def test_layout_refresh_replaces_only_managed_settings(self):
        text = sidebar_layout.render("", "System")
        self.assertEqual(sidebar_layout.render(text, "System"), text)
        dark = tomllib.loads(sidebar_layout.render(text, "Dark", "Slate"))
        self.assertEqual(dark["theme"]["name"], "gruvbox")
        self.assertNotIn("light", dark["theme"]["custom"])

    def test_tabbar_segments(self):
        panes = [dict(focused=True, cwd="/example/shop", tokens={"tabbar": "To-do 3"})]
        self.assertEqual(sidebar_tabbar.compose(panes, self.options), "shop · To-do 3")
        self.options["extras"] = False
        self.assertEqual(sidebar_tabbar.compose(panes, self.options), "shop")

    def test_session_title_precedes_short_agent_name(self):
        groups = agent_order.Groups(snapshot(dict(a=None), a="architect"), {})
        agent = dict(workspace_id="a", name="demo-123", tokens={"role": "architect"})
        for terminal, tab, pane, expected in (
            ("Architect::Demo::App", "1", None, "Architect::Demo::App"),
            ("shell", "Architect::Ops", None, "Architect::Ops"),
            (None, "1", "PR::Reviewer", "PR::Reviewer"),
            ("Coordinator", "1", None, "Coordinator"),
        ):
            agent["terminal_title_stripped"] = terminal
            row = sidebar_rows.tokens(
                agent, groups, tab, "done", 0, self.options, pane=pane
            )
            self.assertEqual(row["side_lead_done"], "✓ " + expected)

    def test_antigravity_and_gemini_have_distinct_marks(self):
        self.assertEqual(sidebar_rows.icon({"agent": "agy"}, "Font"), "\ue1b2")
        self.assertEqual(sidebar_rows.icon({"agent": "gemini"}, "Font"), "\ue1ae")

    def test_worker_shares_band_and_has_its_own_mark(self):
        data = snapshot(dict(a=None, b="a"), a="architect")
        groups = agent_order.Groups(data, {})
        agent = dict(
            workspace_id="b",
            agent="claude",
            name="Worker::Index",
            terminal_title_stripped="Architect::Demo",
        )
        row = sidebar_rows.tokens(agent, groups, None, "done", 0, self.options)
        self.assertEqual(row["side_done"], "✓ Index")
        self.assertEqual(row["side_band"], "▎")
        self.assertTrue(row["side_icon"])
        self.assertEqual(sidebar.patch(dict(tokens={**row, "role": "worker"}), row), {})

    def test_group_aligns_titles_and_fades_the_entire_idle_worker(self):
        data = snapshot(dict(a=None, b="a"), a="architect")
        groups = agent_order.Groups(data, {"colors": {"a": "Pink"}})
        groups.worktrees["b"] = "repo"
        lead = dict(workspace_id="a", name="Architect::Demo", agent="claude")
        worker = dict(
            workspace_id="b",
            name="short",
            agent="codex",
            terminal_title_stripped="perf(db): covering index",
        )

        def render(agent, status):
            return sidebar_rows.tokens(agent, groups, "1", status, 0, self.options)

        head = render(lead, "done")
        done = render(worker, "done")
        self.assertEqual(head["side_band"].replace("█", "▎"), done["side_band"])
        self.assertEqual(done["side_done"], "✓ perf(db): covering index")
        for status in ("fresh", "idle", "stale"):
            faded = render(worker, status)
            self.assertEqual(faded["side_" + status], "perf(db): covering index")
            self.assertEqual(faded[f"side_{status}_icon"], done["side_icon"])
            self.assertIsNone(sidebar.patch({"tokens": done}, faded)["side_icon"])
            self.assertIsNone(
                sidebar.patch({"tokens": faded}, done)[f"side_{status}_icon"]
            )

    def test_worker_title_falls_back_to_named_tab_and_pane(self):
        worker = dict(name="short")
        self.assertEqual(
            sidebar_rows.worker_title(worker, "Review changes", "pane"),
            "Review changes",
        )
        self.assertEqual(
            sidebar_rows.worker_title(worker, "1", "Review changes"), "Review changes"
        )

    def test_large_frame_resumes_after_budget(self):
        renderer = sidebar.Renderer()
        rows = [("pane", dict(pane_id=i), {"side_idle": "·"}) for i in range(300)]
        with patch.object(agent_order, "call") as rpc:
            renderer.paint(rows)
            self.assertEqual(rpc.call_count, sidebar.WRITE_BUDGET)
            rpc.reset_mock()
            renderer.paint(rows)
            self.assertEqual(
                rpc.call_args_list[0].kwargs["pane_id"], sidebar.WRITE_BUDGET
            )
