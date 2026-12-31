import App from "#app/App.vue";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import { full, harbor, meadow, tide } from "#test/agents/sample.ts";
import { fakeMac, signedIn } from "#test/fakeMac.ts";
import { FakeStream, fakeStreams } from "#test/fakeStream.ts";
import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
afterEach(() => vi.unstubAllGlobals());

async function open(wide: boolean, sendInitial = true) {
  vi.stubGlobal("matchMedia", () => Object.assign(new EventTarget(), { matches: wide }));
  fakeMac({ "/api/session": [signedIn(), signedIn()] });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();

  const agentsTab = app.findAll("nav button")[1];
  await agentsTab?.trigger("click");
  await flushPromises();

  async function send(list: AgentsSnapshot) {
    newest().send("agents", list);
    await flushPromises();
  }

  if (sendInitial) {
    await send(full);
  }

  return {
    app,
    newest,
    send,
    pick: (row: number) => app.findAll(".kit-row button")[row]?.trigger("click"),
    marked: () => app.findAll('.kit-row [aria-current="true"]').map((row) => row.text()),
    detail: () => app.find("section h2").text(),
    sheet: () => app.find("[role=dialog]"),
  };
}

test("a wide page shows the first agent, keeps the picked one and falls back when it is gone", async () => {
  const page = await open(true);
  assert.equal(page.detail(), "Coordinator");

  await page.pick(2);
  assert.equal(page.detail(), tide.name);

  await page.send({ ...full, coordinator: null });
  assert.equal(page.detail(), tide.name);
  assert.equal(page.marked().length, 1);
  assert.match(page.marked()[0] ?? "", /tide/);
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send({
    ...full,
    coordinator: null,
    groups: [{ band: 0, architect: meadow, workers: [] }],
  });
  assert.equal(page.detail(), meadow.name);
});

test("a narrow page opens the picked agent in the sheet and closes it when the agent is gone", async () => {
  const page = await open(false);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
  assert.equal(page.marked().length, 0);

  await page.pick(2);
  assert.equal(page.sheet().attributes("inert"), undefined);
  assert.match(page.sheet().text(), /tide.*Worker of Harbor.*gpt-5\.4/s);

  await page.send({ ...full, groups: [{ band: 3, architect: harbor, workers: [] }] });
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send(full);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
});

test("opening Agents while the stream is down shows the pause banner and never an empty list", async () => {
  const page = await open(false, false);

  page.newest().fail(FakeStream.CONNECTING);
  await flushPromises();
  assert.match(page.app.text(), /Reconnecting…/);
  assert.doesNotMatch(page.app.text(), /No agents running/);
  assert.doesNotMatch(page.app.text(), /0 working/);

  await page.send(full);
  page.newest().fail(FakeStream.CLOSED);
  await flushPromises();
  assert.match(page.app.text(), /Showing data from/);
  assert.equal(page.app.findAll(".kit-stale").length, 6);
});
