import { isWorking, rowsOf } from "#app/agents/words.ts";
import { prFor } from "#app/todo/links.ts";
import TodoDetail from "#app/todo/TodoDetail.vue";
import TodoList from "#app/todo/TodoList.vue";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import { full as agents, harbor } from "#test/agents/sample.ts";
import { mountInApp } from "#test/inApp.ts";
import { approved, full as prs } from "#test/prs/sample.ts";
import { empty, full, merge, question } from "#test/todo/sample.ts";
import assert from "node:assert/strict";
import { test } from "vitest";
import { h } from "vue";

const card = (names?: AgentsSnapshot) =>
  mountInApp(() =>
    h(TodoList, { list: { ...empty, merges: [merge] }, agents: names, paused: false }),
  );

test("the square has the colour of the group only for one exact name", () => {
  const twice = { ...agents, others: [harbor] };
  assert.equal(card(agents).find(`.kit-dot.band-${harbor.band}`).exists(), true);
  assert.equal(card(twice).find(".kit-dot").exists(), false);
  assert.equal(card().find(".kit-dot").exists(), false);
});

test("a merge shows its gates and its commit only from a live list of PRs", () => {
  const pr = { ...approved, url: "https://github.com/example/shop/pull/214" };
  const list = { ...prs, items: [pr] };

  assert.equal(prFor(merge, list), pr);
  assert.equal(prFor(merge, list, true), undefined);
  assert.equal(prFor(question, list), undefined);
  assert.equal(prFor(merge, { ...list, items: [] }), undefined);

  const detail = mountInApp(() => h(TodoDetail, { list: full, item: merge, pr }));
  assert.match(detail.text(), new RegExp(`Reviewed.*Commit\\s*${pr.head_short}`, "s"));
});

test("a calm list names who works and opens the page of that agent", async () => {
  const picked: string[] = [];
  const onAgent = (id: string) => picked.push(id);
  const calm = mountInApp(() => h(TodoList, { list: empty, agents, paused: false, onAgent }));
  const rows = calm.findAll(".kit-row button");

  assert.match(calm.text(), /All answered.*Nothing needs you right now/s);
  assert.equal(rows.length, rowsOf(agents).filter(isWorking).length);
  assert.ok(rows.length > 0);
  await rows[0]?.trigger("click");
  assert.deepEqual(picked, [rowsOf(agents).find(isWorking)?.id]);
});
