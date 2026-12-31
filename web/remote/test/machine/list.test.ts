import MachineDetail from "#app/machine/MachineDetail.vue";
import MachineList from "#app/machine/MachineList.vue";
import { barTone, itemsOf, type MachineItem, watcherDot, watcherText } from "#app/machine/words.ts";
import type { BarLevel } from "#app/types/BarLevel.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import type { WatcherHealth } from "#app/types/WatcherHealth.ts";
import { mountInApp } from "#test/inApp.ts";
import { claudeUsage, empty, full, swapMetric, unbarredMetric } from "#test/machine/sample.ts";
import assert from "node:assert/strict";
import { test } from "vitest";
import { h } from "vue";

const HOSTILE = "<img src=x onerror=alert(1)>";
const listOf = (list: MachineSnapshot, paused = false) =>
  mountInApp(() => h(MachineList, { list, paused }));
const detailOf = (item: MachineItem | undefined, list = full, paused = false) =>
  mountInApp(() => h(MachineDetail, { list, item, paused }));

test("renders progress bars only when a limit exists and always shows warning limits", () => {
  const list = listOf(full);
  const bars = list.findAll("progress.machine-bar");

  assert.equal(bars.length, 5);
  assert.equal(bars[1]?.classes().includes("bar-warn"), true);
  assert.equal(bars[4]?.classes().includes("bar-over"), true);
  assert.match(list.text(), /Swap\s*512 MB\s*Warns above 1 GB · Normal pressure/);
  assert.match(list.text(), /18,400\s*Warns above 150,000/);
  assert.match(list.text(), /Heavy jobs\s*tooling-vue2, orch-tests/);
  assert.match(list.text(), /All fresh/);
  assert.equal(list.find(".kit-mark-okay").exists(), true);
  assert.doesNotMatch(list.text(), /Run orch doctor/);

  const noBars = listOf({ ...empty, host: [unbarredMetric], watchers: { kind: "Disabled" } });
  assert.equal(noBars.findAll("progress").length, 0);
  assert.match(noBars.text(), /No providers enabled\./);
  assert.match(noBars.text(), /Watchers disabled/);
});

test("reset and avoidance times include the day when not today and appear in list and detail", () => {
  const nowSec = Math.floor(Date.now() / 1000);
  const twoDaysLater = nowSec + 2 * 86_400;
  const otherDay = new Date(twoDaysLater * 1000).getDate();
  const row = { ...claudeUsage, reset_utc: nowSec, avoided_until_utc: twoDaysLater };
  const snap: MachineSnapshot = { ...full, usage: [row] };
  const item = itemsOf(snap)[0];

  for (const view of [listOf(snap), detailOf(item, snap)]) {
    const times = view.findAll("time");
    const avoidTime = times.find(
      (node) => node.attributes("datetime") === new Date(twoDaysLater * 1000).toISOString(),
    );

    assert.match(view.text(), /Resets/);
    assert.match(view.text(), /Avoiding until/);
    assert.ok(avoidTime);
    assert.ok(avoidTime.text().includes(String(otherDay).padStart(2, "0")));
  }
});

const staleSnap: MachineSnapshot = {
  ...full,
  status: { kind: "Stale", data: { last_ok_utc: 0 } },
};
const downSnap: MachineSnapshot = {
  ...empty,
  status: { kind: "Unavailable", data: { since_utc: 0 } },
};

test("stale and paused fresh watchers never show a green dot", () => {
  const watcherItem = itemsOf(full).at(-1);

  for (const [snap, paused] of [
    [staleSnap, false],
    [full, true],
  ] as const) {
    const list = listOf(snap, paused);
    const detail = detailOf(watcherItem, snap, paused);

    for (const view of [list, detail]) {
      assert.equal(view.find(".kit-mark-okay").exists(), false);
      assert.match(view.text(), /Last known fresh/);
    }
  }
});

test("stale watcher labels match in list and detail and mention orch doctor", () => {
  for (const [names, label] of [
    [[], "Some watchers stale"],
    [["inbox", "prs"], "Stale: inbox, prs"],
  ] as [string[], string][]) {
    const snap: MachineSnapshot = { ...full, watchers: { kind: "Stale", data: names } };
    const watcherItem = itemsOf(snap).at(-1);

    for (const view of [listOf(snap), detailOf(watcherItem, snap)]) {
      assert.match(view.text(), new RegExp(label));
      assert.match(view.text(), /Run orch doctor on the Mac\./);
      assert.equal(view.find(".kit-mark-stuck").exists(), true);
    }
  }
});

test("unavailable and partial states never look like an empty healthy machine", () => {
  const down = listOf(downSnap);
  assert.match(down.text(), /Machine data unavailable since.*Machine data unavailable/s);
  assert.doesNotMatch(down.text(), /All fresh/);
  assert.doesNotMatch(down.text(), /No providers enabled/);
  assert.equal(down.findAll("progress").length, 0);
  assert.equal(itemsOf(downSnap).length, 0);

  const partial = listOf({ ...full, failures: [["Usage", 0]] });
  assert.match(partial.text(), /Partial data.*Usage unavailable since/s);
});

test("cap notices show omitted readings and omitted active slots", () => {
  const capped = listOf({ ...full, omitted: 2, slots_omitted: 3 });
  assert.match(capped.text(), /Heavy jobs\s*tooling-vue2, orch-tests · \+3 more/);
  assert.match(capped.text(), /\+2 more readings not shown/);

  const onlyOmittedSlots = listOf({ ...empty, active_slots: [], slots_omitted: 4 });
  assert.match(onlyOmittedSlots.text(), /Heavy jobs\s*\+4 more/);
});

test("detail shows host metric with warning limit, active runs, and Data from only when known", () => {
  const hostItem = itemsOf(full).find((item) => item.id === `host:${swapMetric.id}`);
  const live = detailOf(hostItem, full);
  assert.match(live.text(), /512 MB · warns above 1 GB.*Normal pressure.*tooling-vue2.*Data from/s);

  assert.match(detailOf(hostItem, staleSnap).text(), /Data from/);
  assert.doesNotMatch(detailOf(undefined, downSnap).text(), /Data from/);
});

test("hostile text in every field stays text", () => {
  const snap: MachineSnapshot = {
    ...empty,
    failures: [[HOSTILE, 0]],
    usage: [
      {
        ...claudeUsage,
        provider: HOSTILE,
        window_label: HOSTILE,
        value_text: HOSTILE,
        pace_text: HOSTILE,
      },
    ],
    host: [{ ...swapMetric, label: HOSTILE, value_text: HOSTILE, detail_text: HOSTILE }],
    active_slots: [HOSTILE],
    watchers: { kind: "Stale", data: [HOSTILE] },
  };

  for (const view of [listOf(snap), ...itemsOf(snap).map((item) => detailOf(item, snap))]) {
    assert.equal(view.find("img").exists(), false);
    assert.ok(view.text().includes(HOSTILE));
  }
});

const LEVELS: [BarLevel["kind"], string][] = [
  ["Normal", ""],
  ["Warn", "bar-warn"],
  ["Over", "bar-over"],
];

test.each(LEVELS)("bar level %s maps to class %s", (kind, expected) => {
  assert.equal(barTone({ kind }), expected);
});

const WATCHERS: {
  health: WatcherHealth;
  stale: boolean;
  text: string;
  dot: string | undefined;
}[] = [
  { health: { kind: "Fresh" }, stale: false, text: "All fresh", dot: "ok" },
  { health: { kind: "Fresh" }, stale: true, text: "Last known fresh", dot: undefined },
  { health: { kind: "Disabled" }, stale: false, text: "Watchers disabled", dot: "idle" },
  {
    health: { kind: "Unavailable" },
    stale: false,
    text: "No watcher readings yet.",
    dot: undefined,
  },
  { health: { kind: "Stale", data: [] }, stale: false, text: "Some watchers stale", dot: "warn" },
  { health: { kind: "Stale", data: ["inbox"] }, stale: false, text: "Stale: inbox", dot: "warn" },
];

test.each(WATCHERS)("watcher $text (stale=$stale)", ({ health, stale, text, dot }) => {
  assert.equal(watcherText(health, stale), text);
  assert.equal(watcherDot(health, stale), dot);
});
