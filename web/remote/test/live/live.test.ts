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
  const live = new Live({
    check: () => Promise.resolve(answer),
    lock,
    post: () => Promise.resolve(new Response(null, { status: 204 })),
  });
  live.start();

  return { live, lock, newest };
}

const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);

test("one stream fills each screen", () => {
  const { live, newest } = open();

  newest().send("agents", { rev: 2 });
  newest().send("todo", { rev: 7 });
  live.start();
  assert.deepEqual([live.data.agents.value?.rev, live.data.todo.value?.rev], [2, 7]);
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
  assert.deepEqual(live.pauses.todo.value, {
    text: "Live updates paused. Could not reconnect after 3 retries.",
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
  assert.equal(live.pauses.todo.value?.text, "Live updates paused. Reconnecting…");
  await wait(1_500);
  assert.equal(FakeStream.all.length, 3);
});

test("connecting ends after 8 seconds, also while the browser tries again by itself", async () => {
  const { live, newest } = open();
  const first = newest();
  await wait(5_000);
  first.fail(FakeStream.CONNECTING);
  assert.equal(live.pauses.todo.value?.text, "Reconnecting…");

  await wait(2_999);
  assert.equal(live.pauses.todo.value?.text, "Reconnecting…");
  await wait(1);
  assert.equal(first.readyState, FakeStream.CLOSED);
  assert.match(live.pauses.todo.value?.text ?? "", /^Live updates timed out while connecting\./);
});

const ALL = ["todo", "agents", "prs", "machine"] as const;
const sendTo = (stream: FakeStream, screens: readonly string[]) =>
  screens.forEach((screen) => stream.send(screen, { rev: 1 }));

const pausedOf = ({ pauses }: Live) => ALL.filter((screen) => pauses[screen].value);

/** The newest stream sends only `sent`. The next one opens `after` ms behind the limit. */
async function limitThenRetry(live: Live, sent: readonly string[], after: number) {
  const count = FakeStream.all.length;
  const stream = FakeStream.all[count - 1];
  assert.ok(stream);
  sendTo(stream, sent);
  await wait(8_000 + after - 1);
  assert.deepEqual([FakeStream.all.length, stream.readyState], [count, FakeStream.CONNECTING]);
  assert.equal(pausedOf(live).length, 1);
  await wait(1);
  assert.deepEqual([FakeStream.all.length, stream.readyState], [count + 1, FakeStream.CLOSED]);
  assert.equal(pausedOf(live).length, 1);
}

test.each([
  ["prs", ["todo", "agents", "machine"]],
  ["todo", ["machine", "prs", "agents"]],
] as const)(
  "a missing %s feed is asked for again while the others stay fresh",
  async (name, sent) => {
    const { live, newest } = open();
    await limitThenRetry(live, sent, 1_500);
    assert.equal(
      live.pauses[name].value?.text,
      "Live updates timed out while connecting. Reconnecting…",
    );
    await limitThenRetry(live, sent, 3_000);
    await limitThenRetry(live, sent, 6_000);

    sendTo(newest(), sent);
    await wait(60_000);
    assert.equal(FakeStream.all.length, 4);
    assert.equal(newest().readyState, FakeStream.CONNECTING);
    assert.deepEqual(pausedOf(live), [name]);
    assert.deepEqual(live.pauses[name].value, {
      text: "Live updates timed out while connecting. Could not reconnect after 3 retries.",
      reload: true,
    });

    sendTo(newest(), [name]);
    assert.deepEqual(pausedOf(live), []);
  },
);

test("a late feed ends the retry of its screen", async () => {
  const { live, newest } = open();
  sendTo(newest(), ["todo", "agents", "machine"]);
  await wait(9_000);
  sendTo(newest(), ["prs"]);
  await wait(60_000);
  assert.equal(live.pauses.prs.value, undefined);
  assert.equal(FakeStream.all.length, 1);
});

test("a feed that a new stream leaves out pauses its fresh screen after 8 seconds", async () => {
  const { live, newest } = open();
  sendTo(newest(), ["todo", "agents", "machine"]);
  await wait(9_500);
  sendTo(newest(), ["prs"]);
  await wait(7_999);
  assert.deepEqual(pausedOf(live), []);
  await wait(1);
  assert.deepEqual(pausedOf(live), ["todo", "agents", "machine"]);
});

test("a stream that the browser reopens by itself needs all four feeds again", async () => {
  const { live, newest } = open();
  sendTo(newest(), ALL);
  await wait(60_000);
  newest().fail(FakeStream.CONNECTING);
  sendTo(newest(), ["prs"]);
  await wait(8_000);
  assert.equal(live.pauses.prs.value, undefined);
  assert.match(live.pauses.todo.value?.text ?? "", /timed out/);
});

test("frames of an old stream are ignored", async () => {
  const { live, lock, newest } = open();
  const old = newest();
  old.fail();
  await wait(1_500);
  const current = newest();
  assert.notEqual(current, old);

  old.send("todo", { rev: 9 });
  old.send("locked");
  old.fail();
  assert.equal(lock.mock.calls.length, 0);
  assert.equal(live.data.todo.value, undefined);
  assert.equal(current.readyState, FakeStream.CONNECTING);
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
  assert.equal(live.pauses.todo.value, undefined);
  assert.equal(FakeStream.all.length, 1);
});

test("a hidden page opens no stream", () => {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
  open();
  assert.equal(FakeStream.all.length, 0);
});

const texts = ({ pauses }: Live) =>
  [pauses.todo, pauses.prs, pauses.machine].map((pause) => pause.value?.text);

test("each screen waits for its own snapshot of the first and of every later stream", async () => {
  const { live, newest } = open();
  newest().send("todo", { rev: 1 });
  assert.deepEqual(texts(live), [undefined, "Connecting…", "Connecting…"]);
  newest().send("prs", { rev: 1 });
  assert.deepEqual(texts(live), [undefined, undefined, "Connecting…"]);

  newest().fail();
  await wait(1_500);
  newest().send("todo", { rev: 2 });
  assert.deepEqual(texts(live), [undefined, "Reconnecting…", "Reconnecting…"]);
  assert.equal(live.data.prs.value?.rev, 1);
  newest().send("prs", { rev: 2 });
  assert.deepEqual(texts(live), [undefined, undefined, "Reconnecting…"]);
});

test("a pause is shown only after a second in view, and at once when the page stops trying", async () => {
  const { live, newest } = open();
  const shown = () => live.shown.todo.value !== undefined;
  newest().send("todo", { rev: 1 });
  newest().fail(FakeStream.CONNECTING);
  await wait(999);
  assert.equal(shown(), false);
  newest().send("todo", { rev: 2 });
  await wait(5_000);
  assert.equal(shown(), false);

  live.pause();
  await wait(60_000);
  assert.equal(shown(), false);
  live.come();
  live.start();
  await wait(999);
  assert.equal(shown(), false);
  await wait(1);
  assert.equal(live.shown.todo.value?.text, "Connecting…");
  newest().send("todo", { rev: 3 });
  assert.equal(shown(), false);

  live.clear();
  await wait(5_000);
  assert.equal(shown(), false);
});

test.each([
  ["after its full time is opened again at once", 60_000, 2],
  ["early waits for the browser", 29_000, 1],
])("a complete stream that ends %s", async (_, lasted, streams) => {
  const { live, newest } = open();
  ALL.forEach((screen) => newest().send(screen, { rev: 1 }));
  await wait(lasted);
  newest().fail(FakeStream.CONNECTING);
  assert.equal(FakeStream.all.length, streams);
  assert.equal(live.pauses.todo.value?.text, "Reconnecting…");

  newest().fail(FakeStream.CONNECTING);
  assert.equal(FakeStream.all.length, streams);
});

test.each(["{", "null", "[]"])("the text %s pauses its own screen until a good one", (text) => {
  const { live, newest } = open();
  newest().send("todo", { rev: 1 });
  newest().send("prs", { rev: 1 });

  newest().dispatchEvent(new MessageEvent("prs", { data: text }));
  assert.deepEqual(texts(live).slice(0, 2), [undefined, "The Mac sent data that cannot be read."]);
  assert.equal(live.data.prs.value?.rev, 1);

  newest().send("prs", { rev: 2 });
  assert.equal(live.pauses.prs.value, undefined);
});

test("a restarted Mac with a lower rev is shown", async () => {
  const { live, newest } = open();
  const empty = { questions: [], merges: [], stuck: [], later: [], failures: [] };
  newest().send("todo", { rev: 9, ...empty });
  const old = newest();
  old.fail();
  await wait(5_000);
  assert.notEqual(newest(), old);
  newest().send("todo", { rev: 1, ...empty });
  assert.equal(live.data.todo.value?.rev, 1);
  live.clear();
});
