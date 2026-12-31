import { approved, full as prs } from "#test/prs/sample.ts";
import { openFeed } from "#test/selection.ts";
import { full, question } from "#test/todo/sample.ts";
import { enableAutoUnmount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test } from "vitest";

enableAutoUnmount(afterEach);

const open = (wide: boolean) => openFeed("todo", wide, full);

test("a wide page shows the first item, keeps the picked one and falls back when it is gone", async () => {
  const page = await open(true);
  assert.equal(page.detail(), question.title);

  await page.pick(1);
  await page.send({ ...full, questions: [{ ...question, id: "w-0", title: "New" }, question] });
  assert.match(page.detail(), /Keep the theme/);
  assert.equal(page.marked().length, 1);
  assert.match(page.marked()[0] ?? "", /Keep the theme/);
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send({ ...full, merges: [] });
  assert.equal(page.detail(), question.title);
});

test("a narrow page opens the picked item in the sheet and closes it when the item is gone", async () => {
  const page = await open(false);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
  assert.equal(page.marked().length, 0);

  await page.pick(0);
  assert.equal(page.sheet().attributes("inert"), undefined);
  assert.match(page.sheet().text(), /date picker.*First free day/s);

  await page.send({ ...full, questions: [] });
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send(full);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
});

test("the sheet of a merge shows the gates of its PR", async () => {
  const page = await open(false);
  const pr = { ...approved, url: "https://github.com/example/shop/pull/214" };
  page.newest().send("prs", { ...prs, items: [pr] });
  await page.pick(1);

  assert.match(page.sheet().text(), /Harbor wants to merge.*Reviewed.*Commit/s);
});
