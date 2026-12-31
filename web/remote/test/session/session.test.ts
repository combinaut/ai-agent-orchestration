import { Session } from "#app/session/Session.ts";
import { fakeMac, json, signedIn, signedOut } from "#test/fakeMac.ts";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

const ACTIVITY = "/api/activity";
const CHECK = "/api/session";
const gone = () => json(null, 410);

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

function tap(tag = "button", isTrusted = true) {
  return { isTrusted, target: document.createElement(tag) } as unknown as Event;
}

async function open(replies: Parameters<typeof fakeMac>[0]) {
  const mac = fakeMac(replies);
  const clearData = vi.fn<() => void>();
  const session = new Session(clearData);
  await session.check();

  return { mac, clearData, session };
}

test("the session ends by itself one second after the time left, without a network", async () => {
  const { session, clearData } = await open({ [CHECK]: [signedIn(60)] });

  await vi.advanceTimersByTimeAsync(60_999);
  assert.equal(session.phase.value, "in");
  await vi.advanceTimersByTimeAsync(1);
  assert.equal(session.phase.value, "out");
  assert.equal(clearData.mock.calls.length, 1);
  assert.equal(session.unreachable.value, true);
});

test("a page that wakes up after the end clears its data before it asks", async () => {
  const { session, clearData } = await open({ [CHECK]: [signedIn(60), "silent"] });
  vi.setSystemTime(Date.now() + 61_000);

  void session.arrive();
  assert.equal(session.phase.value, "out");
  assert.equal(clearData.mock.calls.length, 1);
});

test("a check that began before a lock-out does not sign in again", async () => {
  const { session } = await open({ [CHECK]: [signedIn(), signedIn(), signedOut()] });

  const old = session.check();
  session.lock();
  assert.equal(await old, "dropped");
  await vi.advanceTimersByTimeAsync(0);
  assert.equal(session.phase.value, "out");
});

test("a check gives up after 4 seconds and leaves the session as it is", async () => {
  const { session } = await open({ [CHECK]: [signedIn(), "silent"] });

  const answer = session.check();
  await vi.advanceTimersByTimeAsync(4_000);
  assert.equal(await answer, "unreachable");
  assert.equal(session.phase.value, "in");
});

test("an old token is replaced once and the request sent again once", async () => {
  const { mac, session } = await open({
    [CHECK]: [signedOut("old"), signedOut("new")],
    "/auth": [gone(), gone(), json("never")],
  });

  assert.equal((await session.post("/auth", "login")).status, 410);
  assert.deepEqual(
    mac.sent("/auth").map((call) => call.csrf),
    ["old", "new"],
  );
});

test("a request of an ended session is not sent again", async () => {
  const { mac, session } = await open({
    [CHECK]: [signedIn(), signedOut()],
    "/signout": [gone()],
  });

  await session.post("/signout", null);
  assert.equal(mac.sent("/signout").length, 1);
  assert.equal(session.phase.value, "out");
});

test("only a real tap on a button or link counts, at most once in 30 seconds", async () => {
  const { mac, session } = await open({
    [CHECK]: [signedIn(60)],
    [ACTIVITY]: [json(300), json(300)],
  });

  await session.tapped(tap("button", false));
  await session.tapped(tap("p"));
  assert.equal(mac.sent(ACTIVITY).length, 0);

  await session.tapped(tap());
  await vi.advanceTimersByTimeAsync(29_999);
  await session.tapped(tap("a"));
  assert.equal(mac.sent(ACTIVITY).length, 1);
  await vi.advanceTimersByTimeAsync(1);
  await session.tapped(tap("a"));
  assert.equal(mac.sent(ACTIVITY).length, 2);

  await vi.advanceTimersByTimeAsync(200_000);
  assert.equal(session.phase.value, "in");
});

test("a refused tap locks the page", async () => {
  const { clearData, session } = await open({
    [CHECK]: [signedIn(), signedOut()],
    [ACTIVITY]: [json(null, 401)],
  });

  await session.tapped(tap());
  assert.equal(session.phase.value, "out");
  assert.equal(clearData.mock.calls.length > 0, true);
});

test("a late answer to a tap leaves a newer session alone", async () => {
  const { promise, resolve } = Promise.withResolvers<Response>();
  const { session } = await open({ [CHECK]: [signedIn(), signedIn()], [ACTIVITY]: [promise] });

  const tapped = session.tapped(tap());
  session.lock();
  await vi.advanceTimersByTimeAsync(0);
  resolve(json(null, 401));
  await tapped;
  assert.equal(session.phase.value, "in");
});

test("leaving the page aborts a running check", async () => {
  const { session } = await open({ [CHECK]: [signedIn(), "silent"] });

  const answer = session.check();
  session.leave();
  await vi.advanceTimersByTimeAsync(0);
  const signal = vi.mocked(fetch).mock.lastCall?.[1]?.signal;
  assert.equal(signal?.aborted, true);
  assert.equal(await answer, "dropped");
  assert.equal(session.phase.value, "checking");
});

test("a hidden page does not end or renew the session until it is shown again", async () => {
  const { mac, session } = await open({ [CHECK]: [signedIn(60), signedIn(300)] });

  session.leave();
  await vi.advanceTimersByTimeAsync(200_000);
  assert.equal(mac.sent(CHECK).length, 1);
  assert.equal(session.phase.value, "checking");

  assert.equal(await session.arrive(), "in");
  assert.equal(mac.sent(CHECK).length, 2);
});

test.each([
  ["old token", gone],
  ["good", () => json(300)],
])("a late %s activity answer starts nothing on the hidden page", async (_, late) => {
  const { promise, resolve } = Promise.withResolvers<Response>();
  const { mac, session } = await open({ [CHECK]: [signedIn(60)], [ACTIVITY]: [promise] });

  const tapped = session.tapped(tap());
  session.leave();
  resolve(late());
  await tapped;
  await vi.advanceTimersByTimeAsync(400_000);
  assert.deepEqual([mac.sent(CHECK).length, mac.sent(ACTIVITY).length], [1, 1]);
  assert.equal(session.phase.value, "checking");
});
