import App from "#app/App.vue";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import { fakeMac, signedIn } from "#test/fakeMac.ts";
import { FakeStream, fakeStreams } from "#test/fakeStream.ts";
import { full, geminiUsage, swapMetric } from "#test/machine/sample.ts";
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

  const machineTab = app.findAll("nav button")[3];
  await machineTab?.trigger("click");
  await flushPromises();

  async function send(list: MachineSnapshot) {
    newest().send("machine", list);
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

test("a wide page keeps the picked reading across updates and falls back when it is gone", async () => {
  const page = await open(true);
  assert.equal(page.detail(), "Claude · 5h window");

  await page.pick(2);
  assert.equal(page.detail(), swapMetric.label);

  await page.send({ ...full, usage: [geminiUsage] });
  assert.equal(page.detail(), swapMetric.label);
  assert.equal(page.marked().length, 1);

  await page.send({ ...full, usage: [geminiUsage], host: [] });
  assert.equal(page.detail(), "Gemini · Daily");
});

test("a narrow page opens a reading in the sheet and closes it when the reading disappears", async () => {
  const page = await open(false);
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.pick(0);
  assert.equal(page.sheet().attributes("inert"), undefined);
  assert.match(page.sheet().text(), /Claude.*5h window.*68% used/s);

  await page.send({ ...full, usage: [geminiUsage] });
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send(full);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
});

test("opening Machine while the stream is down pauses and drops the green watcher dot", async () => {
  const page = await open(false, false);

  page.newest().fail(FakeStream.CONNECTING);
  await flushPromises();
  assert.match(page.app.text(), /Reconnecting…/);
  assert.doesNotMatch(page.app.text(), /All fresh/);

  await page.send(full);
  assert.equal(page.app.find(".machine-dot-ok").exists(), true);

  page.newest().fail(FakeStream.CLOSED);
  await flushPromises();
  assert.match(page.app.text(), /Showing data from/);
  assert.equal(page.app.find(".machine-dot-ok").exists(), false);
  assert.match(page.app.text(), /Last known fresh/);
});
