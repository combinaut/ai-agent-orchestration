import PrsDetail from "#app/prs/PrsDetail.vue";
import PrsList from "#app/prs/PrsList.vue";
import { stateOf, statusOf, stepsOf } from "#app/prs/words.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { PrState } from "#app/types/PrState.ts";
import { harbor } from "#test/agents/sample.ts";
import { mountInApp } from "#test/inApp.ts";
import { approved, empty, failing, full, threads } from "#test/prs/sample.ts";
import assert from "node:assert/strict";
import { test } from "vitest";
import { h } from "vue";

const HOSTILE = "<img src=x onerror=alert(1)>";
const listOf = (list: PrsSnapshot, paused = false) =>
  mountInApp(() => h(PrsList, { list, paused }));
const detailOf = (item: PrItem, list = full, paused = false) =>
  mountInApp(() => h(PrsDetail, { list, item, paused }));

test("the list shows status words, quiet merge note, and live green mark on approved PRs", () => {
  const list = listOf(full);
  const shown = list.text();

  assert.doesNotMatch(shown, /\d open|Updated/);
  assert.match(shown, /Ready to merge.*2 checks failed.*Comments open/s);
  assert.match(shown, /CI and the sweep are checked again at the merge\./);
  assert.doesNotMatch(shown, /sweep on Mac/);
  assert.doesNotMatch(shown, /Failing/);
  assert.equal(list.findAll(".kit-mark-okay").length, 1);
  assert.equal(list.findAll(".kit-stale").length, 0);
});

const staleSnap: PrsSnapshot = {
  ...full,
  status: { kind: "Stale", data: { last_ok_utc: 0 } },
};
const unavailableSnap: PrsSnapshot = {
  ...full,
  status: { kind: "Unavailable", data: { since_utc: 0 } },
};
const unreadableSnap: PrsSnapshot = { ...full, unreadable: 2 };
const partialSnap: PrsSnapshot = { ...full, failures: [["Settings", 0]] };

const UNTRUSTED: [string, PrsSnapshot, boolean][] = [
  ["stale", staleSnap, false],
  ["unavailable", unavailableSnap, false],
  ["unreadable", unreadableSnap, false],
  ["partial failure", partialSnap, false],
  ["paused stream", full, true],
];

test.each(UNTRUSTED)("no green mark or gate tick appears on %s data", (_, snap, paused) => {
  const list = listOf(snap, paused);
  const detail = detailOf(approved, snap, paused);

  for (const view of [list, detail]) {
    assert.equal(view.find(".kit-mark-okay").exists(), false);
    assert.doesNotMatch(view.text(), /✓/);
  }
  assert.equal(list.findAll(".kit-stale").length, 3);
});

const oldEmpty: PrsSnapshot = { ...empty, status: { kind: "Stale", data: { last_ok_utc: 0 } } };
const downEmpty: PrsSnapshot = {
  ...empty,
  status: { kind: "Unavailable", data: { since_utc: 0 } },
};
const setupEmpty: PrsSnapshot = { ...empty, status: { kind: "Unconfigured" } };

test("an empty live list says there are no open pull requests", () => {
  assert.match(listOf(empty).text(), /No open pull requests/);
});

const DISTINCT_EMPTY: [string, PrsSnapshot, RegExp][] = [
  ["stale", oldEmpty, /PR data unreachable — last updated.*Pull requests unavailable/s],
  ["unavailable", downEmpty, /PR data unavailable since.*Pull requests unavailable/s],
  ["unconfigured", setupEmpty, /Pull requests not set up.*Set pr\.author in orch settings/s],
  ["unreadable", { ...empty, unreadable: 1 }, /1 unreadable.*Pull requests unavailable/s],
  [
    "partial",
    { ...empty, failures: [["PR owners", 0]] },
    /PR owners unavailable since.*Pull requests unavailable/s,
  ],
  ["cap reached", { ...empty, omitted: 2 }, /\+2 more PRs not shown/],
];

test.each(DISTINCT_EMPTY)("a %s snapshot never claims no open pull requests", (_, snap, text) => {
  const shown = listOf(snap).text();

  assert.match(shown, text);
  assert.doesNotMatch(shown, /No open pull requests/);
});

test("stale snapshots say when the PR data was last updated, and unreadable never says 0 open", () => {
  const staleText = listOf(staleSnap).text();
  assert.match(staleText, /PR data unreachable — last updated/);

  const unreadableText = listOf({ ...empty, unreadable: 1 }).text();
  assert.match(unreadableText, /1 unreadable · excluded from the list/);
  assert.doesNotMatch(unreadableText, /0 open/);

  const oldUnreadable = listOf({ ...oldEmpty, unreadable: 1 }).text();
  assert.match(oldUnreadable, /PR data unreachable — last updated/);
  assert.doesNotMatch(oldUnreadable, /0 open/);
});

test("a list without a set-up author gives the instruction once", () => {
  assert.equal(listOf(setupEmpty).text().split("Set pr.author").length, 2);
});

test("cap notice renders alongside shown PRs", () => {
  assert.match(listOf({ ...full, omitted: 4 }).text(), /\+4 more PRs not shown/);
});

test("the detail shows failing checks, metadata, GitHub link and update time when known", () => {
  const view = detailOf(failing);
  const link = view.find("a");

  assert.match(view.text(), /2 checks failed.*example\/shop#214.*Harbor.*main.*a1b2c3d4/s);
  assert.match(view.text(), /lint and unit-tests failed/);
  assert.match(view.text(), /Reviewed.*Defended/s);
  assert.match(view.text(), /Updated/);
  assert.equal(link.attributes("href"), failing.url);
  assert.equal(link.attributes("rel"), "noopener noreferrer");

  assert.match(detailOf(approved, staleSnap).text(), /Updated/);
  assert.doesNotMatch(detailOf(approved, downEmpty).text(), /Updated/);
  assert.doesNotMatch(detailOf(approved, setupEmpty).text(), /Updated/);
});

test("hostile text in every field stays text", () => {
  const bad: PrItem = {
    ...threads,
    repo: HOSTILE,
    title: HOSTILE,
    owner: HOSTILE,
    base: HOSTILE,
    head_short: HOSTILE,
    failures: [HOSTILE],
  };
  const snap: PrsSnapshot = { ...empty, items: [bad], failures: [[HOSTILE, 0]] };

  for (const view of [listOf(snap), detailOf(bad, snap)]) {
    assert.equal(view.find("img").exists(), false);
    assert.ok(view.text().includes(HOSTILE));
  }
});

const STATES: [PrState["kind"], string, string][] = [
  ["ChecksFailing", "Checks failing", "fail"],
  ["ChangesRequested", "Changes requested", "fail"],
  ["UnresolvedThreads", "Comments open", "asks"],
  ["ApprovedOldHead", "Approved (old head)", "asks"],
  ["Approved", "Approved", "okay"],
  ["InReview", "In review", "calm"],
];

test.each(STATES)("state %s reads %s with sign %s", (kind, label, sign) => {
  assert.deepEqual(stateOf({ kind }), { label, sign });
});

const STATUS: [PrItem, string, string[]][] = [
  [approved, "Ready to merge", ["Reviewed", "Defended"]],
  [
    { ...approved, gate: { review: true, defense: false } },
    "Approved",
    ["Reviewed", "Not defended yet"],
  ],
  [failing, "2 checks failed", ["lint and unit-tests failed", "Reviewed", "Defended"]],
  [{ ...failing, failures: [] }, "Checks failing", ["Reviewed", "Defended"]],
  [threads, "Comments open", ["Reviewed", "Not defended yet"]],
];

test.each(STATUS)("the status of %o reads %s, then %o", (item, status, steps) => {
  assert.equal(statusOf(item), status);
  assert.deepEqual(
    stepsOf(item).map(({ text }) => text),
    steps,
  );
});

test("ready pull requests stand first, under a heading of their own", () => {
  const list = listOf(full);
  const headings = list.findAll("h2");
  const rows = list.findAll(".kit-row button");

  assert.deepEqual(
    headings.map((heading) => heading.text()),
    ["Ready for you", "In work"],
  );
  assert.match(rows[0]?.text() ?? "", /Trim stale cache.*Ready to merge.*216/s);
  assert.doesNotMatch(listOf({ ...full, items: [failing] }).text(), /Ready for you/);
});

test("rows name the repository only when there are several", () => {
  const other = { ...threads, repo: "example/docs" };

  assert.doesNotMatch(listOf(full).text(), /example\/shop/);
  assert.match(
    listOf({ ...full, items: [failing, other] }).text(),
    /example\/shop.*example\/docs/s,
  );
});

test("the page links to its agent only when one agent has that name", async () => {
  const picked: string[] = [];
  const view = mountInApp(() =>
    h(PrsDetail, {
      list: full,
      item: failing,
      agent: harbor,
      onAgent: (id: string) => picked.push(id),
    }),
  );

  await view.find(".agent-row button").trigger("click");
  assert.deepEqual(picked, [harbor.id]);

  const alone = detailOf(failing);
  assert.equal(alone.find(".agent-row").exists(), false);
  assert.match(alone.text(), /Agent\s*Harbor/);
});
