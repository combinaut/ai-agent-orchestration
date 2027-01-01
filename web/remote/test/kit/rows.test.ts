import KitAction from "#app/kit/KitAction.vue";
import KitRow from "#app/kit/KitRow.vue";
import KitSource from "#app/kit/KitSource.vue";
import KitTabs from "#app/kit/KitTabs.vue";
import { timeText } from "#app/kit/time.ts";
import type { PrsStatus } from "#app/types/PrsStatus.ts";
import { mountInApp } from "#test/inApp.ts";
import { mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { test } from "vitest";
import { h } from "vue";

const TABS = [
  { name: "todo", label: "To do", icon: "todo", alert: "has open items" },
  { name: "agents", label: "Agents", icon: "agents" },
] as const;

test("tabs are buttons with the open one marked and open items announced", async () => {
  const picked: string[] = [];
  const onPick = (name: string) => picked.push(name);
  const tabs = mountInApp(() => h(KitTabs, { tabs: TABS, active: "todo", onPick }));
  const [todo, agents] = tabs.findAll("button");

  assert.equal(tabs.findAll("button").length, TABS.length);
  assert.equal(tabs.find("nav").attributes("aria-label"), "Screens");
  assert.equal(todo?.attributes("aria-current"), "page");
  assert.equal(agents?.attributes("aria-current"), undefined);
  assert.equal(todo?.find(".kit-alert-dot").exists(), true);
  assert.equal(todo?.find(".sr-only").text(), "has open items");
  assert.doesNotMatch(agents?.text() ?? "", /open/);

  await agents?.trigger("click");
  assert.deepEqual(picked, ["agents"]);
});

test("a tab with alert shows a problem dot", () => {
  const withAlert = [
    { name: "more", label: "More", icon: "more", alert: "needs attention" },
  ] as const;
  const tabs = mountInApp(() => h(KitTabs, { tabs: withAlert, active: "more" }));
  const more = tabs.find("button");

  assert.equal(more.find(".kit-alert-dot").exists(), true);
  assert.match(more.text(), /needs attention/);
});

test("a row is a button, shows hostile text as text and says when it is selected", async () => {
  const title = "<img src=x onerror=alert(1)>";
  const props = { title, text: "Coordinator", sign: "okay", selected: true } as const;
  const row = mountInApp(() => h(KitRow, props));
  const button = row.find("button");

  assert.equal(button.attributes("aria-current"), "true");
  assert.equal(row.find("img").exists(), false);
  assert.ok(row.text().includes(title));
  assert.ok(row.find(".kit-mark-okay").exists());

  await button.trigger("click");
  assert.equal(row.findComponent(KitRow).emitted("pick")?.length, 1);
});

const EPOCH = timeText(0);
const STATES: [PrsStatus, string][] = [
  [{ kind: "Live" }, ""],
  [{ kind: "Stale", data: { last_ok_utc: 0 } }, `GitHub unreachable — last updated ${EPOCH}`],
  [{ kind: "Unavailable", data: { since_utc: 0 } }, `GitHub unavailable since ${EPOCH}`],
];

test.each(STATES)("a source says that it is $kind", (status, text) => {
  const props = { name: "GitHub", status };

  const source = mount(KitSource, { props });
  assert.equal(source.text(), text);
  assert.equal(source.find(".kit-banner").exists(), false);
});

test("a live source names each part that cannot be read", () => {
  const status: PrsStatus = { kind: "Live" };
  const failures: [string, number][] = [["Questions", 0]];
  const source = mount(KitSource, { props: { name: "To do", status, failures } });

  assert.equal(source.text(), `Questions unavailable since ${EPOCH}`);
});

test("an action button uses the platform rounded pill form", () => {
  const action = mountInApp(() => h(KitAction, { label: "Sign in", busy: false, error: "" }));

  assert.equal(action.find("button").classes().includes("rounded-full"), true);
});

test("a time of today has no date", () => {
  const now = new Date(2026, 11, 31, 12, 0);
  const seconds = now.getTime() / 1000;

  assert.doesNotMatch(timeText(seconds, now), /31/);
  assert.match(timeText(seconds - 86_400, now), /30/);
});
