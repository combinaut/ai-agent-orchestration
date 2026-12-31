import { Live } from "#app/live/Live.ts";
import type { Answer } from "#app/session/Session.ts";
import { FakeStream, fakeStreams } from "#test/fakeStream.ts";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

function open(answer: Answer = "in") {
  const newest = fakeStreams();
  const lock = vi.fn<() => void>();
  const live = new Live({ check: () => Promise.resolve(answer), lock });
  live.start();

  return { live, lock, newest };
}

const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);

test("one stream fills each screen and ends the pause", () => {
  const { live, newest } = open();
  assert.equal(live.pause.value?.text, "Connecting…");

  newest().send("agents", { rev: 2 });
  newest().send("todo", { rev: 7 });
  live.start();
  assert.deepEqual([live.data.agents.value?.rev, live.data.todo.value?.rev], [2, 7]);
  assert.equal(live.pause.value, undefined);
  assert.deepEqual(
    FakeStream.all.map((one) => one.url),
    ["/api/stream"],
  );
});

test("it tries again after 1.5, 3 and 6 seconds and then offers a reload", async () => {
  const { live, newest } = open();

  async function opensAfter(ms: number) {
    const before = FakeStream.all.length;
    newest().fail();
    await wait(ms - 1);
    assert.equal(FakeStream.all.length, before);
    await wait(1);
    assert.equal(FakeStream.all.length, before + 1);
  }

  await opensAfter(1_500);
  await opensAfter(3_000);
  await opensAfter(6_000);

  newest().fail();
  await wait(60_000);
  assert.equal(FakeStream.all.length, 4);
  assert.deepEqual(live.pause.value, {
    text: "Live updates are running in another tab on this device. Could not reconnect after 3 retries.",
    reload: true,
  });
});

test("a frame gives all retries back and data stays during a pause", async () => {
  const { live, newest } = open("unreachable");
  newest().fail();
  await wait(1_500);
  newest().send("todo", { rev: 1 });

  newest().fail();
  await wait(0);
  assert.equal(live.data.todo.value?.rev, 1);
  assert.equal(live.pause.value?.text, "Live updates paused. Reconnecting…");
  await wait(1_500);
  assert.equal(FakeStream.all.length, 3);
});

test("connecting ends after 8 seconds, also while the browser tries again by itself", async () => {
  const { live, newest } = open();
  const first = newest();
  await wait(5_000);
  first.fail(FakeStream.CONNECTING);
  assert.equal(live.pause.value?.text, "Reconnecting…");

  await wait(2_999);
  assert.equal(live.pause.value?.text, "Reconnecting…");
  await wait(1);
  assert.equal(first.readyState, FakeStream.CLOSED);
  assert.match(live.pause.value?.text ?? "", /^Live updates timed out while connecting\./);
});

test("frames of an old stream are ignored", async () => {
  const { live, newest } = open();
  const old = newest();
  old.fail();
  await wait(1_500);

  old.send("todo", { rev: 9 });
  old.send("locked");
  assert.equal(live.data.todo.value, undefined);
});

test("a lock-out is passed on, and clearing leaves nothing to retry", async () => {
  const { live, lock, newest } = open();
  newest().send("todo", { rev: 1 });
  newest().send("locked");
  assert.equal(lock.mock.calls.length, 1);

  newest().fail();
  live.clear();
  await wait(60_000);
  assert.equal(live.data.todo.value, undefined);
  assert.equal(live.pause.value, undefined);
  assert.equal(FakeStream.all.length, 1);
});

test("a hidden page opens no stream", () => {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
  open();
  assert.equal(FakeStream.all.length, 0);
});
