import App from "#app/App.vue";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { fakeMac, signedIn } from "#test/fakeMac.ts";
import { fakeStreams } from "#test/fakeStream.ts";
import { full, question } from "#test/todo/sample.ts";
import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
afterEach(() => vi.unstubAllGlobals());

async function open(wide: boolean) {
  vi.stubGlobal("matchMedia", () => Object.assign(new EventTarget(), { matches: wide }));
  fakeMac({ "/api/session": [signedIn()] });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();

  async function send(list: TodoSnapshot) {
    newest().send("todo", list);
    await flushPromises();
  }

  await send(full);

  return {
    send,
    pick: (row: number) => app.findAll(".kit-row button")[row]?.trigger("click"),
    marked: () => app.findAll('.kit-row [aria-current="true"]').map((row) => row.text()),
    detail: () => app.find("section h2").text(),
    sheet: () => app.find("[role=dialog]"),
  };
}

test("a wide page shows the first item, keeps the picked one and falls back when it is gone", async () => {
  const page = await open(true);
  assert.match(page.detail(), /Keep the theme/);

  await page.pick(1);
  await page.send({ ...full, questions: [{ ...question, id: "w-0", title: "New" }, question] });
  assert.equal(page.detail(), question.title);
  assert.equal(page.marked().length, 1);
  assert.match(page.marked()[0] ?? "", /date picker/);
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send({ ...full, questions: [] });
  assert.match(page.detail(), /Keep the theme/);
});

test("a narrow page opens the picked item in the sheet and closes it when the item is gone", async () => {
  const page = await open(false);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
  assert.equal(page.marked().length, 0);

  await page.pick(1);
  assert.equal(page.sheet().attributes("inert"), undefined);
  assert.match(page.sheet().text(), /date picker.*First free day/s);

  await page.send({ ...full, questions: [] });
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send(full);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
});
