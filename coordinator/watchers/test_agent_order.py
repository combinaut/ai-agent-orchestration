import fcntl
import json
import os
import tempfile
from unittest.mock import patch

from test_support import IsolatedTestCase

import agent_order as panel


def snapshot(spaces, **roles):
    return {
        "workspaces": [
            {"workspace_id": key, "tokens": {"owner": owner}}
            for key, owner in spaces.items()
        ],
        "panes": [
            {"workspace_id": key, "tokens": {"role": role}}
            for key, role in roles.items()
        ],
    }


class AgentOrderTest(IsolatedTestCase):
    def test_groups_and_new_architect(self):
        data = snapshot(
            dict(
                worker="a", other="missing", b="b", a=None, c=None, helper="b", top=None
            ),
            top="coordinator",
            **dict.fromkeys(["a", "b", "c"], "architect"),
        )
        groups = panel.Groups(data, {"order": ["gone", "a", "b"]})
        self.assertEqual(groups.order, ["a", "b", "c"])
        self.assertEqual(
            groups.spaces(), ["top", "a", "worker", "b", "helper", "c", "other"]
        )

        restored = snapshot(dict.fromkeys(groups.ids))
        restarted = panel.Groups(restored, groups.state())
        self.assertEqual(restarted.spaces(), groups.spaces())
        restored["workspaces"][0]["tokens"]["owner"] = "c"
        self.assertEqual(
            panel.Groups(restored, groups.state()).spaces()[-2:], ["worker", "other"]
        )

    def test_shortcuts_outside_groups_and_at_edges_do_not_activate(self):
        self.data["workspaces"].insert(0, {"workspace_id": "other"})
        for key, step in [("a", -1), ("b", 1), ("other", 1)]:
            os.environ["HERDR_WORKSPACE_ID"] = key
            panel.apply(step=step)
            self.rpc.assert_called_with("session.snapshot")
            self.assertFalse(panel.order_path().exists())

    def setUp(self):
        home = self.enterContext(tempfile.TemporaryDirectory())
        env = dict(HOME=home, HERDR_SOCKET_PATH="test", HERDR_WORKSPACE_ID="worker")
        self.enterContext(patch.dict(os.environ, env))
        panel.order_path().parent.mkdir()
        spaces = dict(a=None, b=None, worker="a")
        self.data = snapshot(spaces, a="architect", b="architect")
        self.rpc = self.enterContext(
            patch.object(panel, "call", return_value={"snapshot": self.data})
        )

    def test_worker_action_moves_group_and_survives_recycle(self):
        expected = ["b", "a", "worker"]
        panel.apply(step=1)
        self.rpc.assert_called_with("workspace.move_block", workspace_ids=expected)
        self.rpc.reset_mock()
        self.data["panes"].clear()
        panel.watch_pass()
        self.rpc.assert_called_with("workspace.move_block", workspace_ids=expected)

    def test_first_pass_pins_coordinator_and_saves_current_architect_sequence(self):
        self.data["workspaces"].reverse()
        self.data["workspaces"].append({"workspace_id": "top"})
        self.data["panes"].append(
            dict(workspace_id="top", tokens=dict(role="coordinator"))
        )
        panel.watch_pass()
        self.rpc.assert_any_call("agent.view.set", **panel.VIEW)
        self.rpc.assert_called_with(
            "workspace.move_block", workspace_ids=["top", "b", "a", "worker"]
        )
        self.assertEqual(
            json.loads(panel.order_path().read_text())["order"], ["b", "a"]
        )

    def test_rejected_first_move_releases_view(self):
        self.rpc.side_effect = [{"snapshot": self.data}, {}, RuntimeError("closed"), {}]
        with self.assertRaises(RuntimeError):
            panel.watch_pass()
        self.rpc.assert_called_with("agent.view.clear", source=panel.VIEW["source"])
        self.assertFalse(panel.order_path().exists())

    def test_owner_overrides_worktree_parent(self):
        data = snapshot(
            dict(main=None, other=None, linked=None),
            main="architect",
            other="architect",
        )
        for index in (0, 2):
            data["workspaces"][index]["worktree"] = dict(
                repo_key="demo", is_linked_worktree=index == 2
            )
        self.assertEqual(panel.Groups(data, {}).spaces(), ["main", "linked", "other"])
        data["workspaces"][2]["tokens"]["owner"] = "other"
        self.assertEqual(panel.Groups(data, {}).spaces(), ["main", "other", "linked"])

    def test_busy_sessions_skip_background_work(self):
        with panel.order_path().with_suffix(".lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            panel.watch_pass()
        self.rpc.assert_not_called()
