import { FakeStream } from "#test/fakeStream.ts";
import { full, geminiUsage, swapMetric } from "#test/machine/sample.ts";
import { openFeed } from "#test/selection.ts";
import { enableAutoUnmount } from "@vue/test-utils";
import { fakeWaits } from "#test/waits.ts";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
afterEach(() => vi.unstubAllGlobals());

const open = (wide: boolean, sendInitial = true) =>
  openFeed("machine", wide, sendInitial ? full : undefined);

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
  const wait = fakeWaits();
  const page = await open(false, false);

  page.newest().fail(FakeStream.CONNECTING);
  await wait(1_000);
  assert.match(page.app.text(), /Reconnecting…/);
  assert.doesNotMatch(page.app.text(), /All fresh/);

  await page.send(full);
  assert.equal(page.app.find(".kit-mark-okay").exists(), true);

  page.newest().fail(FakeStream.CLOSED);
  await wait(1_000);
  assert.match(page.app.text(), /Showing data from/);
  assert.equal(page.app.find(".kit-mark-okay").exists(), false);
  assert.match(page.app.text(), /Last known fresh/);
});
