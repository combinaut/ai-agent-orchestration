import AgentsDetail from "#app/agents/AgentsDetail.vue";
import AgentsList from "#app/agents/AgentsList.vue";
import { aiText, bandOf, barText, familyOf, roleText, stateOf, taskOf } from "#app/agents/words.ts";
import type { AgentRow } from "#app/types/AgentRow.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { AgentState } from "#app/types/AgentState.ts";
import type { AiFamily } from "#app/types/AiFamily.ts";
import { coord, empty, full, harbor, lone, meadow, scout, tide } from "#test/agents/sample.ts";
import { mountInApp } from "#test/inApp.ts";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { test } from "vitest";
import { h, nextTick, ref } from "vue";

const HOSTILE = "<img src=x onerror=alert(1)>";
const ROOT = resolve(process.cwd(), "../..");
const read = (path: string) => readFileSync(resolve(ROOT, path), "utf8");
const listOf = (list: AgentsSnapshot, paused = false) =>
  mountInApp(() => h(AgentsList, { list, paused }));
const detailOf = (item: AgentRow, list = full, paused = false) =>
  mountInApp(() => h(AgentsDetail, { list, item, paused }));

test("the list shows one card per group, workers set in, finished agents folded", async () => {
  const folds: string[] = [];
  const open = ref(new Set<string>());
  const onFold = (card: string) => folds.push(card);
  const list = mountInApp(() =>
    h(AgentsList, { list: full, open: open.value, paused: false, onFold }),
  );
  const names = () => list.findAll(".agent-name").map((name) => name.text());

  assert.deepEqual(
    list.findAll("h2").map((title) => title.text()),
    ["Other agents"],
  );
  assert.equal(list.findAll("ul").length, 4);
  assert.doesNotMatch(list.text(), /\d working|Updated/);
  assert.deepEqual(
    list.findAll(".agent-sub .agent-name").map((name) => name.text()),
    [tide.name, scout.name],
  );
  assert.equal(names().includes(lone.name), false);

  const fold = list.find(".agent-fold button");
  assert.match(fold.text(), /1 finished/);
  assert.equal(fold.attributes("aria-expanded"), "false");
  await fold.trigger("click");
  assert.deepEqual(folds, ["others"]);

  open.value = new Set(folds);
  await nextTick();
  assert.equal(list.find(".agent-fold button").attributes("aria-expanded"), "true");
  assert.equal(names().at(-1), lone.name);
});

const WORDS: [AgentRow, RegExp, string | undefined][] = [
  [harbor, /Working$/, undefined],
  [{ ...harbor, state: { kind: "Waiting" } }, /Asks you$/, ".kit-mark-asks"],
  [tide, /Waiting$/, ".kit-mark-asks"],
  [scout, /Error$/, ".kit-mark-fail"],
  [meadow, /Idle$/, undefined],
];

test.each(WORDS)("the row of %o ends with its state", (row, word, mark) => {
  const shown = listOf({ ...empty, coordinator: row }).find(".agent-row");

  assert.match(shown.text(), word);
  assert.equal(shown.find(".kit-work").exists(), row.state.kind === "Working");
  assert.equal(shown.find(".kit-mark").exists(), mark !== undefined);
  assert.equal(mark === undefined || shown.find(mark).exists(), true);
});

test("sidebar swatches and family colours match the values from Rust", () => {
  const kitCss = read("web/remote/src/kit/kit.css");
  const agentsCss = read("web/remote/src/agents/agents.css");
  const swatches = [
    ...read("src/domain/agents/colors.rs").matchAll(/\("[^"]+", "(#[0-9a-f]{6})"\)/g),
  ];
  const families = [
    ...read("src/domain/agents/family.rs").matchAll(/\("([a-z]+)", "(#[0-9a-f]{6})"\)/g),
  ];

  assert.equal(swatches.length, 16);
  for (const [index, match] of swatches.entries()) {
    assert.match(kitCss, new RegExp(`\\.band-${index}\\s*\\{\\s*--band:\\s*${match[1]};`));
  }

  assert.ok(families.length >= 3);
  for (const match of families) {
    assert.match(agentsCss, new RegExp(`\\.ai-${match[1]}\\s*\\{\\s*color:\\s*${match[2]};`));
  }

  assert.match(agentsCss, /width:\s*0\.3rem/);
  assert.doesNotMatch(agentsCss, /white-space:\s*nowrap/);
});

const old: AgentsSnapshot = { ...empty, status: { kind: "Stale", data: { last_ok_utc: 0 } } };
const lost: AgentsSnapshot = { ...empty, status: { kind: "Unavailable", data: { since_utc: 0 } } };

test("an empty live list says no agents are running", () => {
  const shown = listOf({ ...empty, order_degraded: true }).text();

  assert.match(shown, /Sidebar order unavailable; showing default colours\./);
  assert.match(shown, /No agents running/);
  assert.match(shown, /Running agents appear here automatically\./);
});

const NOT_EMPTY: [string, AgentsSnapshot, RegExp][] = [
  ["stale", old, /Herdr unreachable — last updated.*Herdr unavailable/s],
  ["unavailable", lost, /Herdr unavailable since.*Herdr unavailable/s],
  ["cap reached with zero shown", { ...empty, omitted: 3 }, /\+3 more agents not shown/],
];

test.each(NOT_EMPTY)("an empty list that is %s never says no agents running", (_, list, text) => {
  const shown = listOf(list).text();

  assert.match(shown, text);
  assert.doesNotMatch(shown, /No agents running/);
  if (list.status.kind !== "Live") {
    assert.doesNotMatch(shown, /0 working/);
  }
});

test("the cap notice shows the omitted count alongside shown rows", () => {
  const shown = listOf({ ...full, omitted: 5 }).text();

  assert.match(shown, /\+5 more agents not shown/);
});

test("rows look stale while the source is old or the stream is paused", () => {
  assert.equal(listOf(full).findAll(".kit-stale").length, 0);
  assert.equal(listOf(full, true).findAll(".kit-stale").length, 6);
  assert.equal(listOf({ ...full, status: old.status }).findAll(".kit-stale").length, 6);
});

test("the detail shows role, state, AI, and update time only when known", () => {
  assert.match(
    detailOf(tide).text(),
    /Worker of Harbor.*Waiting for answer.*Codex · gpt-5\.4.*Updated/s,
  );
  assert.match(detailOf(meadow).text(), /Architect.*Idle.*Pi · Model unknown/s);
  assert.match(detailOf(lone).text(), /Worker.*Done.*Kiro · kiro-1/s);
  assert.match(detailOf(coord, { ...full, status: old.status }).text(), /Updated/);
  assert.doesNotMatch(detailOf(coord, { ...full, status: lost.status }).text(), /Updated/);
  assert.equal(detailOf(harbor, full, true).find(".kit-stale").exists(), true);
});

test("hostile text in every field stays text", () => {
  const bad: AgentRow = {
    ...tide,
    name: HOSTILE,
    owner_name: HOSTILE,
    model: HOSTILE,
    task: HOSTILE,
    family: { kind: "Other", data: HOSTILE },
  };
  const snap: AgentsSnapshot = { ...empty, coordinator: bad };

  for (const view of [listOf(snap), detailOf(bad, snap)]) {
    assert.equal(view.find("img").exists(), false);
    assert.ok(view.text().includes(HOSTILE));
  }
});

test("agent task renders when present and leaves no line or gap when missing", () => {
  const list = listOf(full);
  assert.equal(list.findAll(".agent-task").length, 4);
  assert.match(list.text(), /Waiting for a date picker choice/);

  assert.equal(detailOf(tide).find(".agent-task-card").text(), "Waiting for a date picker choice");
  assert.equal(detailOf(meadow).find(".agent-task-card").exists(), false);
  assert.equal(taskOf({ ...meadow, task: "   " }), undefined);
});

test("the task in what the Mac sends stands in the row and on the page", () => {
  const sent: AgentsSnapshot = JSON.parse(read("tests/fixtures/remote/agents.json"));
  const [group] = sent.groups;
  const [worker] = group?.workers ?? [];
  assert.ok(sent.coordinator && worker);

  const rows = listOf(sent).findAll(".agent-row");
  const tasks = rows.map((row) => row.findAll(".agent-task").map((line) => line.text()));
  assert.deepEqual(tasks, [[], [], ["Building the date picker"], []]);

  assert.equal(detailOf(worker, sent).find(".agent-task-card").text(), "Building the date picker");
  assert.equal(detailOf(sent.coordinator, sent).find(".agent-task-card").exists(), false);
});

const STATES: [AgentState["kind"], string, string][] = [
  ["Working", "Working", "ok"],
  ["Waiting", "Waiting for answer", "warn"],
  ["Error", "Error", "err"],
  ["Done", "Done", "idle"],
  ["Idle", "Idle", "idle"],
  ["Unknown", "Status unknown", "idle"],
];

test.each(STATES)("state %s maps to %s with dot %s", (kind, label, dot) => {
  assert.deepEqual(stateOf({ kind }), { label, dot });
});

const FAMILIES: [AiFamily, string, string][] = [
  [{ kind: "Claude" }, "Claude", "ai-claude"],
  [{ kind: "Codex" }, "Codex", "ai-codex"],
  [{ kind: "Gemini" }, "Gemini", "ai-gemini"],
  [{ kind: "Pi" }, "Pi", "ai-pi"],
  [{ kind: "Cursor" }, "Cursor", "ai-other"],
  [{ kind: "Other", data: "Custom" }, "Custom", "ai-other"],
  [{ kind: "Unknown" }, "Unknown AI", "ai-other"],
];

test.each(FAMILIES)("family %o maps to %s with tone %s", (family, label, tone) => {
  const info = familyOf(family);

  assert.equal(info.label, label);
  assert.equal(info.tone, tone);
});

test("band clamps to 0..15 and role/AI text formats cleanly", () => {
  assert.equal(bandOf({ ...scout, band: 99 }), 15);
  assert.equal(roleText(coord), "Coordinator");
  assert.equal(roleText({ ...coord, role: { kind: "Worker" } }), "Worker");
  assert.equal(aiText(meadow), "Pi · Model unknown");
  assert.equal(barText(meadow), "Pi");
  assert.equal(aiText(coord), "Claude · claude-opus-4-6");
  assert.equal(barText(coord), "Claude · opus-4-6");
});

test.each(["Gemini", "Claude", "Codex"] as const)("chat shows only %s without a model", (kind) => {
  assert.equal(barText({ ...coord, family: { kind }, model: null }), kind);
});

test("chat shows the Gemini model label once", () => {
  const row = { ...coord, family: { kind: "Gemini" } as const, model: "Gemini Hydrogen (Medium)" };
  assert.equal(barText(row), "Gemini Hydrogen (Medium)");
});
