import { eventOf, item, pageOf } from "#test/chat/sample.ts";
import App from "#app/App.vue";
import { fakeMac, type Reply, signedIn, signedOut } from "#test/fakeMac.ts";
import { FakeStream, fakeStreams } from "#test/fakeStream.ts";
import { full as fullAgents } from "#test/agents/sample.ts";
import { full as fullPrs } from "#test/prs/sample.ts";
import { empty, full } from "#test/todo/sample.ts";
import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import { fakeWaits } from "#test/waits.ts";
import assert from "node:assert/strict";
import { afterEach, onTestFinished, test, vi } from "vitest";
import { openApp } from "#test/openApp.ts";

const CHECK = "/api/session";
const list = { ...full, omitted: 99 };

enableAutoUnmount(afterEach);
afterEach(() => vi.restoreAllMocks());

async function show(state: DocumentVisibilityState) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  document.dispatchEvent(new Event("visibilitychange"));
  await flushPromises();
}

test.each([false, true])(
  "the To do tab marks open items without a number (wide %s)",
  async (wide) => {
    const { app, newest } = await openApp({ [CHECK]: [signedIn()] }, { wide });

    newest().send("todo", { ...empty, omitted: 1 });
    await flushPromises();
    assert.ok(app.find("nav button .kit-alert-dot").exists());
    newest().send("todo", list);
    await flushPromises();
    assert.ok(app.find("nav button .kit-alert-dot").exists());

    assert.doesNotMatch(app.find("nav button").text(), /\d/);
    assert.match(app.find("nav button").text(), /has open items/);
    newest().send("todo", empty);
    await flushPromises();
    assert.equal(app.find("nav button").text(), "To do");
    assert.equal(app.find("nav button .kit-alert-dot").exists(), false);
  },
);

test("old gate marks stay hidden while a new stream has sent only another screen", async () => {
  history.replaceState(null, "", "/prs");
  const { app, newest } = await openApp({ [CHECK]: [signedIn(), signedIn()] });
  newest().send("prs", fullPrs);
  await flushPromises();
  assert.equal(app.find(".kit-mark-okay").exists(), true);

  await reconnect(newest);
  newest().send("todo", list);
  await flushPromises();
  assert.equal(app.find(".kit-mark-okay").exists(), false);
  assert.match(app.text(), /Offline, as of/);
});

const states = (part: { findAll: (selector: string) => { text: () => string }[] }) =>
  part.findAll(".kit-bar-state").map((state) => state.text());

test("a first start shows grey shapes, and one small word only after a second", async () => {
  vi.useFakeTimers();
  onTestFinished(() => void vi.useRealTimers());
  const { promise, resolve } = Promise.withResolvers<Response>();
  fakeMac({ [CHECK]: [promise] });
  const newest = fakeStreams();
  const app = mount(App);
  await vi.advanceTimersByTimeAsync(999);
  assert.equal(app.find(".kit-shape").exists(), true);
  assert.equal(app.text(), "");

  await vi.advanceTimersByTimeAsync(1);
  assert.equal(app.text(), "Connecting…");

  resolve(signedIn());
  await vi.advanceTimersByTimeAsync(0);
  assert.equal(app.find("nav").exists(), true);
  assert.equal(app.find(".kit-shape").exists(), true);
  assert.deepEqual(states(app), ["Connecting…"]);
  assert.equal(app.find(".kit-banner").exists(), false);

  newest().send("todo", full);
  await vi.advanceTimersByTimeAsync(0);
  assert.deepEqual(states(app), [""]);
});

/** Ends the open stream and lets the page open the next one. */
async function reconnect(newest: () => FakeStream) {
  vi.useFakeTimers();
  newest().fail();
  await vi.advanceTimersByTimeAsync(1_500);
  vi.useRealTimers();
}

test("the To do dot stays through reconnect until its feed reports no open items", async () => {
  history.replaceState(null, "", "/prs");
  const { app, newest } = await openApp({ [CHECK]: [signedIn(), signedIn()] });
  newest().send("todo", list);
  newest().send("prs", fullPrs);
  await flushPromises();
  const dot = () => app.find("nav button .kit-alert-dot").exists();
  assert.equal(dot(), true);

  await reconnect(newest);
  newest().send("prs", fullPrs);
  await flushPromises();
  assert.equal(app.find(".kit-mark-okay").exists(), true);
  assert.equal(dot(), true);

  newest().send("todo", empty);
  await flushPromises();
  assert.equal(app.find("nav button").text(), "To do");
  assert.equal(app.find("nav button .kit-alert-dot").exists(), false);
});

test("an open detail and its focus stay across a normal reconnect, marked as paused", async () => {
  const replies = { [CHECK]: [signedIn(), signedIn()] };
  const { app, newest } = await openApp(replies, { wide: false, attachTo: document.body });
  newest().send("todo", full);
  await flushPromises();
  await app.findAll(".kit-row button")[0]?.trigger("click");
  await flushPromises();
  const sheet = app.find("[role=dialog]");
  const focused = document.activeElement;
  assert.equal(focused?.tagName, "H2");

  await reconnect(newest);
  assert.match(sheet.text(), /Offline, as of.*First free day/s);
  assert.equal(sheet.find(".kit-mark-asks").exists(), false);
  assert.equal(sheet.attributes("inert"), undefined);
  assert.ok(document.activeElement === focused);

  newest().send("todo", full);
  await flushPromises();
  assert.doesNotMatch(sheet.text(), /Offline/);
  assert.match(sheet.text(), /First free day/);
  assert.ok(document.activeElement === focused);
});

test("rows and an open detail go when the session time ends, also without a network", async () => {
  vi.stubGlobal("matchMedia", () => Object.assign(new EventTarget(), { matches: false }));
  vi.useFakeTimers();
  onTestFinished(() => void vi.useRealTimers());
  fakeMac({ [CHECK]: [signedIn(60)] });
  const newest = fakeStreams();
  const app = mount(App);
  await vi.advanceTimersByTimeAsync(0);
  newest().send("todo", full);
  await vi.advanceTimersByTimeAsync(0);
  await app.findAll(".kit-row button")[0]?.trigger("click");

  newest().fail();
  await vi.advanceTimersByTimeAsync(60_999);
  assert.match(app.find("[role=dialog]").text(), /First free day/);
  assert.match(app.text(), /Could not reconnect after 3 retries/);

  await vi.advanceTimersByTimeAsync(1);
  assert.doesNotMatch(app.text(), /Harbor|First free day/);
  assert.match(app.text(), /Sign in/);
  assert.equal(app.find("[role=dialog]").exists(), false);
});

/** A narrow PR page with a check mark, a To do dot and its focus. */
async function openPrDetail(answers: Reply[], secondsLeft?: number) {
  history.replaceState(null, "", "/prs");
  const { app, newest } = await openApp(
    { [CHECK]: [signedIn(secondsLeft), ...answers] },
    { wide: false, attachTo: document.body },
  );
  newest().send("todo", list);
  newest().send("prs", fullPrs);
  await flushPromises();
  await app.find(".kit-row button").trigger("click");
  await flushPromises();
  assert.equal(app.find(".kit-mark-okay").exists(), true);
  assert.ok(app.find("nav button .kit-alert-dot").exists());
  const focused = document.activeElement;
  assert.equal(focused?.tagName, "H2");

  /** What of the first snapshots is still on the page. */
  function look() {
    const page = app.find(".kit-push");

    return {
      rows: app.find(".kit-row").exists(),
      detail: page.exists() && page.attributes("inert") === undefined,
      focus: document.activeElement === focused,
      word: page.exists() && /Connecting…|Offline, as of/.test(page.text()),
      banner: app.find(".kit-page .kit-banner").exists(),
      checks: app.find(".kit-mark-okay").exists(),
      dot: app.find("nav button .kit-alert-dot").exists(),
      signIn: app.text().includes("Sign in"),
    };
  }

  return { app, newest, look };
}

const OLD = {
  rows: true,
  detail: true,
  focus: true,
  word: true,
  banner: false,
  checks: false,
  dot: true,
  signIn: false,
};
/** The first second of a return looks as the page did before. */
const SAME = { ...OLD, word: false, checks: true };
const CLEARED = {
  ...OLD,
  dot: false,
  rows: false,
  detail: false,
  focus: false,
  word: false,
  signIn: true,
};

/** Moves the wall clock alone, as a sleeping phone does. */
function moveClock(ms: number) {
  const now = Date.now() + ms;
  vi.spyOn(Date, "now").mockReturnValue(now);
}

test("a return in time changes nothing for a second, then one small word stands until new data", async () => {
  const wait = fakeWaits();
  const { promise, resolve } = Promise.withResolvers<Response>();
  const { app, newest, look } = await openPrDetail([promise]);

  await show("hidden");
  assert.equal(newest().readyState, FakeStream.CLOSED);
  await wait(10_000);
  assert.deepEqual(look(), SAME);
  moveClock(299_000);
  await show("visible");
  await wait(999);
  assert.deepEqual(look(), SAME);
  await wait(1);
  assert.deepEqual(look(), OLD);
  assert.match(app.find(".kit-push .kit-bar-state").text(), /^Connecting…$/);
  assert.equal(FakeStream.all.length, 1);

  resolve(signedIn());
  await flushPromises();
  assert.equal(FakeStream.all.length, 2);
  assert.deepEqual(look(), OLD);

  newest().send("prs", fullPrs);
  await flushPromises();
  assert.equal(app.find(".kit-mark-okay").exists(), true);
  assert.ok(app.find("nav button .kit-alert-dot").exists());
  newest().send("todo", list);
  await flushPromises();
  assert.ok(app.find("nav button .kit-alert-dot").exists());
});

test.each([
  ["after the limit", 301_000],
  ["with a clock that went backwards", -60_000],
])("a return %s is cleared at once, before the check answers", async (_, ms) => {
  const { app, look } = await openPrDetail(["silent"]);
  await show("hidden");
  moveClock(ms);
  vi.mocked(fetch).mockClear();
  const streams = FakeStream.all.length;

  vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  document.dispatchEvent(new Event("visibilitychange"));
  await app.vm.$nextTick();
  assert.deepEqual(look(), CLEARED);
  assert.equal(vi.mocked(fetch).mock.calls.length, 1);
  assert.equal(FakeStream.all.length, streams);
});

test("a return to a session that ended meanwhile, as by a sign-out in another tab, clears", async () => {
  const { look } = await openPrDetail([signedOut()]);
  await show("hidden");
  await show("visible");
  assert.deepEqual(look(), CLEARED);
  assert.equal(FakeStream.all.length, 1);
});

test("a return without a network keeps the marked rows until the limit is over", async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
  onTestFinished(() => void vi.useRealTimers());
  const { newest, look } = await openPrDetail([], 60);
  await show("hidden");
  vi.setSystemTime(Date.now() + 40_000);
  await show("visible");
  assert.deepEqual(look(), SAME);

  newest().fail();
  await vi.advanceTimersByTimeAsync(20_999);
  assert.deepEqual(look(), OLD);
  await vi.advanceTimersByTimeAsync(1);
  assert.deepEqual(look(), CLEARED);
});

function sendWords(stream: FakeStream) {
  stream.sendText("chat-lease", "lease-1");
  stream.send("chat", eventOf(pageOf([item("a", "Question", "Which date picker?")])));
}

/** The narrow agent page of tide, opened from its row. */
async function openAgentPage(answers: Reply[]) {
  history.replaceState(null, "", "/agents");
  const { app, newest } = await openApp(
    { [CHECK]: [signedIn(), ...answers] },
    { wide: false, attachTo: document.body },
  );
  newest().send("agents", fullAgents);
  await flushPromises();
  await app
    .findAll(".kit-row button")
    .find((row) => row.text().includes("tide"))
    ?.trigger("click");
  await flushPromises();
  sendWords(newest());
  await flushPromises();

  return { app, newest, page: app.find(".kit-push"), focused: document.activeElement };
}

test("a slow return keeps the agent page and its focus, marked until new data", async () => {
  const wait = fakeWaits();
  const { newest, page, focused } = await openAgentPage([signedIn()]);
  assert.equal(focused?.textContent?.trim(), "tide");
  assert.equal(page.find(".kit-stale").exists(), false);

  await show("hidden");
  moveClock(299_000);
  await show("visible");
  assert.equal(page.find(".kit-stale").exists(), false);
  await wait(1_000);
  assert.equal(page.attributes("inert"), undefined);
  assert.match(page.text(), /Connecting….*Which date picker\?/s);
  assert.equal(page.find(".kit-stale").exists(), true);
  assert.ok(document.activeElement === focused);

  newest().send("agents", fullAgents);
  sendWords(newest());
  await flushPromises();
  assert.doesNotMatch(page.text(), /Connecting…/);
  assert.equal(page.find(".kit-stale").exists(), false);
  assert.ok(document.activeElement === focused);
});

test("a return after the limit clears the agent page at once", async () => {
  const { app } = await openAgentPage(["silent"]);
  await show("hidden");
  moveClock(301_000);
  await show("visible");
  assert.equal(app.find(".kit-push").exists(), false);
  assert.doesNotMatch(app.text(), /tide|date picker/);
  assert.match(app.text(), /Sign in/);
});

const dimmed = () => document.documentElement.classList.contains("kit-sheet-open");

test("the limit ends an open sheet without a dimmed page behind the sign-in", async () => {
  const { app, newest } = await openApp(
    { [CHECK]: [signedIn(), "silent"] },
    { wide: false, attachTo: document.body },
  );
  history.replaceState(null, "", "/");
  await app.find("nav button").trigger("click");
  newest().send("todo", full);
  await flushPromises();
  await app.findAll(".kit-row button")[0]?.trigger("click");
  await flushPromises();
  assert.equal(dimmed(), true);

  await show("hidden");
  moveClock(301_000);
  await show("visible");
  assert.match(app.text(), /Sign in/);
  assert.equal(dimmed(), false);
});

test("two quick hops end with one open stream and fresh data", async () => {
  const { app, newest, look } = await openPrDetail(["silent", signedIn()]);
  const first = newest();
  await show("hidden");
  await show("visible");
  await show("hidden");
  await show("visible");
  assert.deepEqual(look(), SAME);
  assert.equal(FakeStream.all.filter((one) => one.readyState !== FakeStream.CLOSED).length, 1);

  first.send("prs", fullPrs);
  first.send("locked");
  await flushPromises();
  assert.deepEqual(look(), SAME);
  newest().send("prs", fullPrs);
  await flushPromises();
  assert.equal(app.find(".kit-mark-okay").exists(), true);
});

test("a page from the back cache after a lock-out holds no rows", async () => {
  const { app, newest } = await openApp({ [CHECK]: [signedIn(), signedOut(), "silent"] });
  newest().send("todo", list);
  await flushPromises();
  newest().send("locked");
  await flushPromises();
  dispatchEvent(new Event("pagehide"));
  dispatchEvent(new Event("pageshow"));
  await flushPromises();
  assert.doesNotMatch(app.text(), /Harbor/);
  assert.match(app.text(), /Sign in/);
});

test("a lock-out shows the sign-in at once", async () => {
  const { app, newest } = await openApp({ [CHECK]: [signedIn(), "silent"] });

  newest().send("locked");
  await app.vm.$nextTick();
  assert.equal(app.find("nav").exists(), false);
  assert.match(app.text(), /Sign in/);
  assert.equal(newest().readyState, FakeStream.CLOSED);
});
