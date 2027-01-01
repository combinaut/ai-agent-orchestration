import { FakeStream } from "#test/fakeStream.ts";
import { approved, full, threads } from "#test/prs/sample.ts";
import { openFeed } from "#test/selection.ts";
import { enableAutoUnmount } from "@vue/test-utils";
import { fakeWaits } from "#test/waits.ts";
import assert from "node:assert/strict";
import { afterEach, onTestFinished, test, vi } from "vitest";

enableAutoUnmount(afterEach);
afterEach(() => vi.unstubAllGlobals());

const open = (wide: boolean, sendInitial = true) =>
  openFeed("prs", wide, sendInitial ? full : undefined);

test("a wide page shows the first PR, keeps the picked one and falls back when it is gone", async () => {
  const page = await open(true);
  assert.equal(page.detail(), approved.title);

  await page.pick(2);
  assert.equal(page.detail(), threads.title);

  await page.send({ ...full, items: [approved, threads] });
  assert.equal(page.detail(), threads.title);
  assert.equal(page.marked().length, 1);
  assert.match(page.marked()[0] ?? "", /date picker/);
  assert.notEqual(page.sheet().attributes("inert"), undefined);

  await page.send({ ...full, items: [approved] });
  assert.equal(page.detail(), approved.title);
});

test("a narrow page pushes the picked PR as a full page and closes it when the PR is gone", async () => {
  const page = await open(false);
  assert.notEqual(page.push().attributes("inert"), undefined);

  await page.pick(1);
  assert.equal(page.push().attributes("inert"), undefined);
  assert.notEqual(page.sheet().attributes("inert"), undefined);
  assert.match(page.push().text(), /PR 214.*lint and unit-tests failed.*example\/shop#214/s);

  await page.send({ ...full, items: [threads] });
  assert.notEqual(page.push().attributes("inert"), undefined);

  await page.send(full);
  assert.notEqual(page.push().attributes("inert"), undefined);
});

test("opening PRs while the stream is down says so in the bar and drops green marks", async () => {
  const wait = fakeWaits();
  const page = await open(false, false);

  page.newest().fail(FakeStream.CONNECTING);
  await wait(1_000);
  assert.match(page.app.text(), /Reconnecting…/);
  assert.doesNotMatch(page.app.text(), /No open pull requests/);

  await page.send(full);
  assert.equal(page.app.find(".kit-mark-okay").exists(), true);

  page.newest().fail(FakeStream.CLOSED);
  await wait(1_000);
  assert.match(page.app.text(), /Showing data from/);
  assert.equal(page.app.find(".kit-mark-okay").exists(), false);
  assert.doesNotMatch(page.app.text(), /✓/);
});

test("a closed page keeps its content until it has slid out, then holds none", async () => {
  const page = await openFeed("prs", false, full);
  await page.pick(1);
  vi.useFakeTimers();
  onTestFinished(() => void vi.useRealTimers());
  await page.push().find("button.kit-push-back").trigger("click");
  assert.notEqual(page.push().attributes("inert"), undefined);
  assert.match(page.push().text(), /PR 214.*lint and unit-tests failed.*example\/shop#214/s);

  await vi.advanceTimersByTimeAsync(700);
  assert.doesNotMatch(page.push().text(), /example|lint/);
});
