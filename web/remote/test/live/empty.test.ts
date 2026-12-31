import { empty as noAgents } from "#test/agents/sample.ts";
import { signedIn } from "#test/fakeMac.ts";
import { empty as noUsage } from "#test/machine/sample.ts";
import { empty as noPrs } from "#test/prs/sample.ts";
import { empty as noTodo } from "#test/todo/sample.ts";
import { enableAutoUnmount } from "@vue/test-utils";
import { fakeWaits } from "#test/waits.ts";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";
import { openApp } from "#test/openApp.ts";

enableAutoUnmount(afterEach);
afterEach(() => vi.unstubAllGlobals());

const SCREENS = [
  {
    tab: "To do",
    event: "todo",
    list: noTodo,
    now: "Nothing needs you right now",
    paused: "Nothing needed you · last update",
    panes: 2,
  },
  {
    tab: "Agents",
    event: "agents",
    list: noAgents,
    now: "No agents running",
    paused: "No agents running · last update",
    panes: 2,
  },
  {
    tab: "PRs",
    event: "prs",
    list: noPrs,
    now: "No open pull requests",
    paused: "No open pull requests · last update",
    panes: 2,
  },
  {
    tab: "Machine",
    event: "machine",
    list: noUsage,
    now: "No providers enabled.",
    paused: "No providers enabled · last update",
    panes: 1,
  },
];

test.each(SCREENS)(
  "an empty $tab screen names its last update while updates are paused",
  async ({ tab, event, list, now, paused, panes }) => {
    const wait = fakeWaits();
    const { app, newest } = await openApp(
      { "/api/session": [signedIn(), new Error("offline")] },
      { wide: true },
    );
    newest().send(event, list);
    await app
      .findAll("nav button")
      .find((one) => one.text().includes(tab))
      ?.trigger("click");
    const times = (text: string) => app.text().split(text).length - 1;
    assert.equal(times(now), panes);
    assert.equal(times("last update"), 0);

    newest().fail();
    await wait(1_000);
    assert.match(app.text(), /Reconnecting/);
    assert.equal(times(paused), panes);
    assert.equal(times("last update"), panes);
  },
);
