import App from "#app/App.vue";
import { full as fullAgents } from "#test/agents/sample.ts";
import { json, signedIn, signedOut } from "#test/fakeMac.ts";
import { fakeStreams } from "#test/fakeStream.ts";
import { full as fullMachine } from "#test/machine/sample.ts";
import { full as fullPrs } from "#test/prs/sample.ts";
import { full as fullTodo } from "#test/todo/sample.ts";
import { enableAutoUnmount, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

const IDLE_SECONDS = 300;
const SNAPSHOTS = { todo: fullTodo, agents: fullAgents, prs: fullPrs, machine: fullMachine };

enableAutoUnmount(afterEach);
beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** Ends the session after five minutes without reported use, as the Mac does. */
function strictMac() {
  let usedAt = Date.now();
  let reports = 0;
  let isDown = false;
  const left = () => IDLE_SECONDS - Math.floor((Date.now() - usedAt) / 1_000);

  function answer(path: string, init: RequestInit = {}) {
    reports += path === "/api/activity" ? 1 : 0;

    if (isDown) {
      return Promise.reject(new Error("no network"));
    }

    if (path === "/api/session") {
      return Promise.resolve(left() > 0 ? signedIn(left()) : signedOut());
    }

    if (left() <= 0) {
      return Promise.resolve(json(null, 410));
    }

    const ago = Number(init.body);
    assert.ok(Number.isInteger(ago) && ago >= 0, `ago ${init.body}`);
    usedAt = Math.max(usedAt, Date.now() - ago * 1_000);

    return Promise.resolve(json(left()));
  }

  vi.stubGlobal("fetch", vi.fn(answer));

  return {
    left,
    reports: () => reports,
    network(works: boolean) {
      isDown = !works;
    },
  };
}

async function open() {
  vi.stubGlobal("matchMedia", () => Object.assign(new EventTarget(), { matches: false }));
  const newest = fakeStreams();
  const mac = strictMac();
  const app = mount(App, { attachTo: document.body });
  await vi.advanceTimersByTimeAsync(0);

  function feed() {
    for (const [screen, data] of Object.entries(SNAPSHOTS)) {
      newest().send(screen, data);
    }
  }

  /** Lets the time pass while a new stream replaces the old one every minute. */
  async function wait(seconds: number) {
    for (let left = seconds; left > 0; left -= 60) {
      feed();
      // oxlint-disable-next-line no-await-in-loop
      await vi.advanceTimersByTimeAsync(Math.min(left, 60) * 1_000 - 2_000);
      newest().fail();
      // oxlint-disable-next-line no-await-in-loop
      await vi.advanceTimersByTimeAsync(2_000);
    }
  }

  return { mac, wait, isIn: () => app.find("nav").exists() };
}

function act(type: string, isTrusted = true) {
  const event = new Event(type, { bubbles: true });
  Object.defineProperty(event, "isTrusted", { value: isTrusted });
  document.querySelector("main")?.dispatchEvent(event);
}

async function show(state: DocumentVisibilityState) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  document.dispatchEvent(new Event("visibilitychange"));
  await vi.advanceTimersByTimeAsync(0);
}

test.each(["pointerdown", "wheel", "keydown", "click"])(
  "20 minutes with a %s now and then keep the session over many streams",
  async (type) => {
    const { mac, wait, isIn } = await open();

    for (let round = 0; round < 5; round += 1) {
      // oxlint-disable-next-line no-await-in-loop
      await wait(240);
      assert.equal(isIn(), true, `round ${round}`);
      act(type);
    }

    await wait(240);
    assert.equal(isIn(), true);
    assert.ok(mac.left() > 0);
  },
);

test("a stream alone keeps nothing, both sides end after five minutes", async () => {
  const { mac, wait, isIn } = await open();

  await wait(240);
  assert.equal(isIn(), true);
  await wait(62);
  assert.deepEqual([isIn(), mac.left() <= 0, mac.reports()], [false, true, 1]);
});

test.each(["pointerdown", "scroll"])("a %s that no person made is not use", async (type) => {
  const { mac, wait, isIn } = await open();

  for (let round = 0; round < 6; round += 1) {
    act(type, type === "scroll");
    // oxlint-disable-next-line no-await-in-loop
    await wait(60);
  }

  assert.deepEqual([isIn(), mac.reports()], [false, 1]);
});

test("constant use is told once a minute, the last use too", async () => {
  const { mac, isIn } = await open();

  for (let second = 0; second < 90; second += 1) {
    act("wheel");
    // oxlint-disable-next-line no-await-in-loop
    await vi.advanceTimersByTimeAsync(1_000);
  }

  assert.equal(mac.reports(), 2);
  await vi.advanceTimersByTimeAsync(30_000);
  assert.equal(mac.reports(), 3);
  assert.ok(mac.left() <= 270 && mac.left() >= 268, `left ${mac.left()}`);
  await vi.advanceTimersByTimeAsync(272_000);
  assert.deepEqual([isIn(), mac.left() <= 0, mac.reports()], [false, true, 3]);
});

test("a report that got lost goes again after a minute, one at a time", async () => {
  const { mac, wait, isIn } = await open();
  await wait(120);
  mac.network(false);
  act("wheel");
  await vi.advanceTimersByTimeAsync(110_000);
  act("wheel");
  assert.equal(mac.reports(), 3);
  mac.network(true);
  await vi.advanceTimersByTimeAsync(11_000);
  assert.deepEqual([isIn(), mac.reports()], [true, 4]);
  assert.ok(mac.left() >= 288, `left ${mac.left()}`);
});

test("lost reports stop with the session", async () => {
  const { mac, isIn } = await open();
  mac.network(false);
  act("wheel");
  await vi.advanceTimersByTimeAsync(900_000);
  assert.equal(isIn(), false);
  assert.ok(mac.reports() <= 6, `${mac.reports()} reports`);
});

test("coming back in time is use, a hidden page tells nothing", async () => {
  const { mac, wait, isIn } = await open();
  await wait(60);
  act("wheel");
  await vi.advanceTimersByTimeAsync(1_000);
  act("wheel");
  await show("hidden");
  const before = mac.reports();
  await vi.advanceTimersByTimeAsync(280_000);
  assert.equal(mac.reports(), before);

  await show("visible");
  assert.deepEqual([isIn(), mac.left(), mac.reports()], [true, IDLE_SECONDS, before + 1]);
});
