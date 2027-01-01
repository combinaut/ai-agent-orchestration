import { full, harbor, meadow, tide } from "#test/agents/sample.ts";
import { openFeed } from "#test/selection.ts";
import { FakeStream } from "#test/fakeStream.ts";
import { enableAutoUnmount, flushPromises } from "@vue/test-utils";
import { fakeWaits } from "#test/waits.ts";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
afterEach(() => vi.unstubAllGlobals());

const open = (wide: boolean, sendInitial = true) =>
  openFeed("agents", wide, sendInitial ? full : undefined);

test("a wide page shows the first agent, keeps the picked one, also when it is gone", async () => {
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
  assert.equal(page.detail(), tide.name);
  assert.equal(page.marked().length, 0);

  await page.pick(0);
  assert.equal(page.detail(), meadow.name);
});

test("an agent that is picked twice stays when it is gone", async () => {
  const page = await open(true);
  await page.pick(0);
  await page.pick(0);
  await page.send({ ...full, coordinator: null });
  assert.equal(page.detail(), "Coordinator");
  assert.equal(page.app.find(".chat").exists(), true);
});

test("a narrow page pushes the picked agent as a full page and keeps it when the agent is gone", async () => {
  const page = await open(false);
  assert.notEqual(page.push().attributes("inert"), undefined);
  assert.equal(page.marked().length, 0);

  await page.pick(2);
  assert.equal(page.push().attributes("inert"), undefined);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
  assert.match(page.push().text(), /Agents.*tide.*Worker of Harbor.*gpt-5\.4/s);

  await page.send({ ...full, groups: [{ band: 3, architect: harbor, workers: [] }] });
  assert.equal(page.push().attributes("inert"), undefined);

  await page.app.find(".kit-push-back").trigger("click");
  await page.send(full);
  assert.notEqual(page.push().attributes("inert"), undefined);
});

test("opening Agents while the stream is down says so in the bar and never an empty list", async () => {
  const wait = fakeWaits();
  const page = await open(false, false);

  page.newest().fail(FakeStream.CONNECTING);
  await wait(1_000);
  assert.match(page.app.text(), /Reconnecting…/);
  assert.doesNotMatch(page.app.text(), /No agents running/);
  assert.doesNotMatch(page.app.text(), /0 working/);

  await page.send(full);
  page.newest().fail(FakeStream.CLOSED);
  await wait(1_000);
  assert.match(page.app.text(), /Showing data from/);
  assert.equal(page.app.findAll(".kit-stale").length, 6);
});

test("an open fold stays open over a tab change", async () => {
  const { app } = await open(false);
  const tabs = app.findAll("nav button");

  await app.find(".agent-fold button").trigger("click");
  await tabs[2]?.trigger("click");
  await flushPromises();
  assert.equal(app.find(".agent-fold").exists(), false);

  await tabs[1]?.trigger("click");
  await flushPromises();
  assert.equal(app.find(".agent-fold button").attributes("aria-expanded"), "true");
});
