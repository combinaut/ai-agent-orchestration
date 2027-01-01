import TodoDetail from "#app/todo/TodoDetail.vue";
import TodoList from "#app/todo/TodoList.vue";
import { stuckSign, stuckText } from "#app/todo/words.ts";
import type { StuckReason } from "#app/types/StuckReason.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { mountInApp } from "#test/inApp.ts";
import { empty, full, merge, question, stuck } from "#test/todo/sample.ts";
import assert from "node:assert/strict";
import { test } from "vitest";
import { h } from "vue";

const HOSTILE = "<img src=x onerror=alert(1)>";
const listOf = (list: TodoSnapshot, paused = false) =>
  mountInApp(() => h(TodoList, { list, paused }));
const detailOf = (item: TodoItem, list = full) => mountInApp(() => h(TodoDetail, { list, item }));

test("the reminder that is due is the open card, the others are rows below it", () => {
  const list = listOf(full);
  const card = list.find(".todo-card");
  const rows = list.findAll(".k-list .kit-row").map((row) => row.text());

  assert.match(card.text(), /Lantern asks · Reminder due.*5m.*date picker/s);
  assert.deepEqual(
    card.findAll("ol li").map((choice) => choice.text()),
    ["First free day", "Today"],
  );
  assert.match(card.text(), /Answer queued on Mac$/);
  assert.equal(rows.length, 2);
  assert.match(rows[0] ?? "", /Keep the theme.*Harbor wants to merge/s);
  assert.match(rows[1] ?? "", /dock-tests.*Meadow is stuck · Waiting 22m/s);
  assert.match(list.text(), /1 snoozed on Mac/);
  assert.doesNotMatch(list.text(), /need you|Updated/);
});

test("without a reminder the card is the first merge", () => {
  const card = listOf({ ...full, questions: [{ ...question, reminder_due: false }] }).find(
    ".todo-card",
  );

  assert.match(card.text(), /Harbor wants to merge.*Approve on your Mac/s);
});

test("a row says that the answer is queued", () => {
  const list = listOf({ ...full, questions: [{ ...question, reminder_due: false }] });

  assert.match(list.find(".k-list").text(), /Lantern asks · Answer queued/);
});

const lost: TodoSnapshot = { ...empty, status: { kind: "Unavailable", data: { since_utc: 0 } } };
const old: TodoSnapshot = { ...empty, status: { kind: "Stale", data: { last_ok_utc: 0 } } };
const partial: TodoSnapshot = { ...empty, failures: [["Questions", 0]] };
const EMPTY: [string, TodoSnapshot, RegExp][] = [
  ["unavailable", lost, /To-do data unavailable since.*To-do list unavailable/s],
  ["stale", old, /To-do data unreachable — last updated.*To-do list unavailable/s],
  ["partial", partial, /Questions unavailable since.*To-do list unavailable/s],
  ["cut", { ...empty, omitted: 1 }, /\+1 more items not shown/s],
];

test("an empty live list says that nothing is needed", () => {
  assert.match(listOf(empty).text(), /Nothing needs you right now/);
});

test.each(EMPTY)("an empty list that is %s never says all clear", (_, list, text) => {
  const shown = listOf(list).text();

  assert.match(shown, text);
  assert.doesNotMatch(shown, /Nothing needs you/);
});

const staleRows = (list: TodoSnapshot, paused = false) =>
  listOf(list, paused).findAll(".kit-stale").length;

test("rows look stale while the source is old or the stream is paused", () => {
  assert.equal(staleRows(full), 0);
  assert.equal(staleRows(full, true), 3);
  assert.equal(staleRows({ ...full, status: old.status }), 3);
});

test("the detail names every choice and opens the PR outside", () => {
  const choices = detailOf(question).findAll("ol li");
  const link = detailOf(merge).find("a");

  assert.deepEqual(
    choices.map((choice) => choice.text()),
    ["First free day", "Today"],
  );
  assert.equal(link.attributes("href"), "https://github.com/example/shop/pull/214");
  assert.equal(link.attributes("rel"), "noopener noreferrer");
  assert.match(detailOf(stuck).text(), /State\s*Waiting 22m/);
});

test("an unavailable list has no time of update in the detail", () => {
  assert.match(detailOf(merge).text(), /Updated/);
  assert.doesNotMatch(detailOf(merge, { ...full, status: lost.status }).text(), /Updated/);
});

test("hostile text in any field stays text", () => {
  const data = { choices: [HOSTILE], in_pane: true, queued: false };
  const pr = { pr_url: "https://github.com/a/b/pull/1", pr_label: HOSTILE };
  const common = { ...question, owner: HOSTILE, title: HOSTILE, age: HOSTILE };
  const items: TodoItem[] = [
    { ...common, kind: { kind: "Question", data } },
    { ...common, id: "w-9", kind: { kind: "Merge", data: pr } },
  ];
  const list: TodoSnapshot = { ...full, questions: items, failures: [[HOSTILE, 0]] };

  for (const view of [listOf(list), ...items.map((item) => detailOf(item, list))]) {
    assert.equal(view.find("img").exists(), false);
    assert.ok(view.text().includes(HOSTILE));
  }
});

const STUCK: [StuckReason["kind"], number | null, string][] = [
  ["Waiting", null, "Waiting"],
  ["Waiting", 0, "Waiting now"],
  ["Waiting", 59, "Waiting 59m"],
  ["ArchitectIdle", 60, "Idle 1h"],
  ["ArchitectIdle", 2880, "Idle 2d"],
  ["Blocked", 5, "Blocked"],
  ["Error", 5, "Error"],
  ["Unreadable", 5, "Status unreadable"],
];

test.each(STUCK)("%s for %s minutes reads %s", (kind, minutes, text) => {
  assert.equal(stuckText({ kind }, minutes), text);
  assert.equal(stuckSign({ kind }), kind === "Error" ? "fail" : "stuck");
});

test("a stuck agent row and detail show why it is stuck with the matching severity mark", () => {
  const errored: TodoItem = {
    ...stuck,
    id: "s-4",
    kind: { kind: "Stuck", data: { reason: { kind: "Error" }, minutes: null } },
  };
  const list = listOf({ ...empty, stuck: [stuck, errored] });
  const rows = list.findAll(".kit-row");

  assert.match(rows[0]?.text() ?? "", /Waiting 22m/);
  assert.equal(rows[0]?.find(".kit-mark-stuck").exists(), true);
  assert.match(rows[1]?.text() ?? "", /Error/);
  assert.equal(rows[1]?.find(".kit-mark-fail").exists(), true);
  assert.equal(detailOf(stuck).find(".kit-mark-stuck").exists(), true);
  assert.equal(detailOf(errored).find(".kit-mark-fail").exists(), true);
});
