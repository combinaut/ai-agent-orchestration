import App from "#app/App.vue";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import { fakeMac, signedIn } from "#test/fakeMac.ts";
import { FakeStream, fakeStreams } from "#test/fakeStream.ts";
import { approved, failing, full, threads } from "#test/prs/sample.ts";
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

  const prsTab = app.findAll("nav button")[2];
  await prsTab?.trigger("click");
  await flushPromises();

  async function send(list: PrsSnapshot) {
    newest().send("prs", list);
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

test("a wide page shows the first PR, keeps the picked one and falls back when it is gone", async () => {
  const page = await open(true);
  assert.equal(page.detail(), failing.title);

  await page.pick(1);
  assert.equal(page.detail(), threads.title);

  await page.send({ ...full, items: [approved, threads] });
  assert.equal(page.detail(), threads.title);
  assert.equal(page.marked().length, 1);
  assert.match(page.marked()[0] ?? "", /date picker/);
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send({ ...full, items: [approved] });
  assert.equal(page.detail(), approved.title);
});

test("a narrow page opens the picked PR in the sheet and closes it when the PR is gone", async () => {
  const page = await open(false);
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.pick(0);
  assert.equal(page.sheet().attributes("inert"), undefined);
  assert.match(page.sheet().text(), /lint, unit-tests/);

  await page.send({ ...full, items: [threads] });
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send(full);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
});

test("opening PRs while the stream is down shows the pause banner and drops green marks", async () => {
  const page = await open(false, false);

  page.newest().fail(FakeStream.CONNECTING);
  await flushPromises();
  assert.match(page.app.text(), /Reconnecting…/);
  assert.doesNotMatch(page.app.text(), /No open pull requests/);

  await page.send(full);
  assert.equal(page.app.find(".band-11").exists(), true);

  page.newest().fail(FakeStream.CLOSED);
  await flushPromises();
  assert.match(page.app.text(), /Showing data from/);
  assert.equal(page.app.find(".band-11").exists(), false);
  assert.doesNotMatch(page.app.text(), /✓/);
});
