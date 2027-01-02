import { signIn } from "#app/session/passkey.ts";
import { Session } from "#app/session/Session.ts";
import { fakeMac, json, signedIn, signedOut } from "#test/fakeMac.ts";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

const ACTIVITY = "/api/activity";
const CHECK = "/api/session";
const gone = () => json(null, 410);

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

async function open(replies: Parameters<typeof fakeMac>[0]) {
  const mac = fakeMac(replies);
  const clearData = vi.fn<() => void>();
  const forget = vi.fn<() => void>();
  const session = new Session({ clear: clearData, forget });
  await session.check();
  clearData.mockClear();
  forget.mockClear();

  return { mac, clearData, forget, session };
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

test("a session of 30 days stays in view for all of them and ends then", async () => {
  const days = 30 * 86_400;
  const { session } = await open({ [CHECK]: [signedIn(days)] });

  await vi.advanceTimersByTimeAsync(days * 1_000);
  assert.equal(session.phase.value, "in");
  assert.equal(vi.mocked(fetch).mock.calls.length, 1);
  await vi.advanceTimersByTimeAsync(1_000);
  assert.equal(session.phase.value, "out");
});

test.each([
  ["at the end", 61_000],
  ["with a clock that went backwards", -1],
])("a page that wakes up %s clears its data before it asks", async (_, ms) => {
  const { session, clearData } = await open({ [CHECK]: [signedIn(60)] });
  const clearedAtRequest: number[] = [];
  vi.mocked(fetch).mockImplementation(() => {
    clearedAtRequest.push(clearData.mock.calls.length);
    return new Promise(() => {});
  });
  session.leave();
  vi.setSystemTime(Date.now() + ms);

  void session.arrive();
  assert.equal(session.phase.value, "out");
  assert.deepEqual(clearedAtRequest, [1]);
});

test("a return in time stays signed in and is confirmed only by the Mac", async () => {
  const { session, clearData } = await open({ [CHECK]: [signedIn(60), signedIn(50)] });
  assert.equal(session.isConfirmed.value, true);
  session.leave();
  vi.setSystemTime(Date.now() + 10_000);

  const answer = session.arrive();
  assert.deepEqual([session.phase.value, session.isConfirmed.value], ["in", false]);
  assert.equal(await answer, "in");
  assert.equal(session.isConfirmed.value, true);
  assert.equal(clearData.mock.calls.length, 0);
});

test("a report from before a hop does not extend the session", async () => {
  const { promise, resolve } = Promise.withResolvers<Response>();
  const { session } = await open({ [CHECK]: [signedIn(60)], [ACTIVITY]: [promise] });
  session.used();
  session.leave();
  vi.setSystemTime(Date.now() + 50_000);
  await session.arrive();
  resolve(json(300));
  await vi.advanceTimersByTimeAsync(0);

  await vi.advanceTimersByTimeAsync(10_999);
  assert.equal(session.phase.value, "in");
  await vi.advanceTimersByTimeAsync(1);
  assert.equal(session.phase.value, "out");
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

test("refused use locks the page", async () => {
  const { clearData, session } = await open({
    [CHECK]: [signedIn(), signedOut()],
    [ACTIVITY]: [json(null, 401)],
  });

  session.used();
  await vi.advanceTimersByTimeAsync(0);
  assert.equal(session.phase.value, "out");
  assert.equal(clearData.mock.calls.length > 0, true);
});

test("a late answer to a report leaves a newer session alone", async () => {
  const { promise, resolve } = Promise.withResolvers<Response>();
  const { session } = await open({ [CHECK]: [signedIn(), signedIn()], [ACTIVITY]: [promise] });

  session.used();
  session.lock();
  await vi.advanceTimersByTimeAsync(0);
  resolve(json(null, 401));
  await vi.advanceTimersByTimeAsync(0);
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
  assert.equal(session.phase.value, "in");
});

test("a hidden page does not end or renew the session until it is shown again", async () => {
  const { mac, session } = await open({ [CHECK]: [signedIn(60), signedIn(300)] });

  session.leave();
  await vi.advanceTimersByTimeAsync(200_000);
  assert.equal(mac.sent(CHECK).length, 1);
  assert.equal(session.phase.value, "in");

  assert.equal(await session.arrive(), "in");
  assert.equal(mac.sent(CHECK).length, 2);
});

test.each([
  ["old token", gone],
  ["good", () => json(300)],
])("a late %s activity answer starts nothing on the hidden page", async (_, late) => {
  const { promise, resolve } = Promise.withResolvers<Response>();
  const { mac, session } = await open({ [CHECK]: [signedIn(60)], [ACTIVITY]: [promise] });

  session.used();
  session.leave();
  resolve(late());
  await vi.advanceTimersByTimeAsync(0);
  await vi.advanceTimersByTimeAsync(400_000);
  assert.deepEqual([mac.sent(CHECK).length, mac.sent(ACTIVITY).length], [1, 1]);
  assert.equal(session.phase.value, "in");
});

test.each([296_000, 200_000, -1_000])(
  "words wait for an unlock, whatever the clock says: %s",
  async (ms) => {
    const { session, forget } = await open({
      [CHECK]: [signedIn(), signedOut(), signedOut(), signedIn()],
    });
    vi.setSystemTime(Date.now() + ms);
    session.lock();
    await vi.advanceTimersByTimeAsync(0);
    await session.check();
    await session.check();
    assert.equal(session.phase.value, "in");
    assert.equal(forget.mock.calls.length, 0);
  },
);

test("an unlock after a sign-out or by another device forgets what waits", async () => {
  const { session, forget } = await open({
    [CHECK]: [signedIn(), signedOut(), signedIn(300, "t-in", "other")],
  });
  session.lock();
  await vi.advanceTimersByTimeAsync(0);
  assert.equal(forget.mock.calls.length, 0);
  await session.check();
  assert.equal(session.phase.value, "in");
  assert.equal(forget.mock.calls.length, 1);
});

test("a sign-out and a refused passkey forget what waits", async () => {
  const { session, forget } = await open({
    [CHECK]: [signedIn(), signedOut()],
    "/signout": [json(null)],
    "/auth": [json(null, 403)],
  });
  vi.setSystemTime(Date.now() + 299_000);
  await session.signOut();
  assert.equal(forget.mock.calls.length, 1);
  await assert.rejects(signIn(session));
  assert.equal(forget.mock.calls.length, 2);
});

test("another device clears the page before it opens", async () => {
  const { session, clearData, forget } = await open({
    [CHECK]: [signedIn(60), signedIn(50, "t-other", "other"), signedIn(50, "t-other", "other")],
  });
  session.leave();

  assert.equal(await session.arrive(), "dropped");
  assert.equal(clearData.mock.calls.length, 1);
  const [cleared = Infinity] = clearData.mock.invocationCallOrder;
  assert.ok((forget.mock.invocationCallOrder.at(-1) ?? 0) > cleared);
  assert.equal(session.phase.value, "checking");
  await vi.advanceTimersByTimeAsync(0);
  assert.equal(session.phase.value, "in");
  assert.equal(clearData.mock.calls.length, 1);
});

test("a message is not sent again as another device", async () => {
  const { mac, session } = await open({
    [CHECK]: [signedIn(60), signedIn(50, "t-other", "other"), signedIn(50, "t-other", "other")],
    "/api/chat": [gone(), json(null)],
  });

  assert.equal((await session.post("/api/chat", {})).status, 410);
  await vi.advanceTimersByTimeAsync(0);
  assert.equal(mac.sent("/api/chat").length, 1);
});

test.each([
  ["refused with an old token", 410],
  ["taken", 200],
])("a sign-out that is %s after a switch leaves the new session alone", async (_, status) => {
  const late = Promise.withResolvers<Response>();
  const { mac, session, clearData } = await open({
    [CHECK]: [signedIn(60), ...Array.from({ length: 4 }, () => signedIn(50, "t-other", "other"))],
    "/signout": [late.promise, json(null)],
  });
  const ending = session.signOut();
  await session.check();
  await vi.advanceTimersByTimeAsync(0);
  assert.equal(session.phase.value, "in");
  late.resolve(json(null, status));
  await ending;
  assert.deepEqual(
    mac.sent("/signout").map((call) => call.csrf),
    ["t-in"],
  );
  assert.equal(mac.sent(CHECK).length, 3);
  assert.equal(clearData.mock.calls.length, 1);
});

test.each([
  ["another device", "t-other", "other"],
  ["a new sign-in of the same device", "t-new", "phone"],
])("a late 401 leaves the session of %s alone", async (_, csrf, device) => {
  const late = Promise.withResolvers<Response>();
  const { session, clearData } = await open({
    [CHECK]: [signedIn(60), ...Array.from({ length: 4 }, () => signedIn(50, csrf, device))],
    "/api/chat/earlier": [late.promise],
  });
  const asked = session.post("/api/chat/earlier", {});
  await session.check();
  await vi.advanceTimersByTimeAsync(0);
  clearData.mockClear();
  late.resolve(json(null, 401));
  assert.equal((await asked).status, 401);
  assert.equal(session.phase.value, "in");
  assert.equal(clearData.mock.calls.length, 0);
});

test("a 401 to any message locks the page", async () => {
  const { session, clearData } = await open({
    [CHECK]: [signedIn(), signedOut()],
    "/api/chat": [json(null, 401)],
  });

  await session.post("/api/chat", {});
  assert.equal(session.phase.value, "out");
  assert.equal(clearData.mock.calls.length, 1);
});
