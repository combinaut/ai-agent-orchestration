import App from "#app/App.vue";
import { fakeMac, signedIn, signedOut } from "#test/fakeMac.ts";
import { FakeStream, fakeStreams } from "#test/fakeStream.ts";
import { full as fullPrs } from "#test/prs/sample.ts";
import { empty, full } from "#test/todo/sample.ts";
import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, onTestFinished, test, vi } from "vitest";

const CHECK = "/api/session";
const list = { ...full, omitted: 99 };

enableAutoUnmount(afterEach);
afterEach(() => vi.restoreAllMocks());

async function show(state: DocumentVisibilityState) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  document.dispatchEvent(new Event("visibilitychange"));
  await flushPromises();
}

test("the To do tab counts all open items", async () => {
  fakeMac({ [CHECK]: [signedIn()] });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();

  newest().send("todo", list);
  await flushPromises();
  assert.match(app.find("nav button").text(), /99\+/);

  newest().send("todo", empty);
  await flushPromises();
  assert.equal(app.find("nav button").text(), "To do");
});

test("old gate marks stay hidden while a new stream has sent only another screen", async () => {
  history.replaceState(null, "", "/prs");
  fakeMac({ [CHECK]: [signedIn(), signedIn()] });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();
  newest().send("prs", fullPrs);
  await flushPromises();
  assert.match(app.text(), /Review ✓/);

  await reconnect(newest);
  newest().send("todo", list);
  await flushPromises();
  assert.doesNotMatch(app.text(), /✓/);
  assert.match(app.text(), /Connecting…/);
});

/** Ends the open stream and lets the page open the next one. */
async function reconnect(newest: () => FakeStream) {
  vi.useFakeTimers();
  newest().fail();
  await vi.advanceTimersByTimeAsync(1_500);
  vi.useRealTimers();
}

test("the To do badge waits for its own feed, also beside a fresh screen", async () => {
  history.replaceState(null, "", "/prs");
  fakeMac({ [CHECK]: [signedIn(), signedIn()] });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();
  newest().send("todo", list);
  newest().send("prs", fullPrs);
  await flushPromises();
  const badge = () => /99\+/.test(app.find("nav button").text());
  assert.equal(badge(), true);

  await reconnect(newest);
  newest().send("prs", fullPrs);
  await flushPromises();
  assert.match(app.text(), /Review ✓/);
  assert.equal(badge(), false);

  newest().send("todo", list);
  await flushPromises();
  assert.equal(badge(), true);
});

test("an open detail and its focus stay across a normal reconnect, marked as paused", async () => {
  vi.stubGlobal("matchMedia", () => Object.assign(new EventTarget(), { matches: false }));
  fakeMac({ [CHECK]: [signedIn(), signedIn()] });
  const newest = fakeStreams();
  const app = mount(App, { attachTo: document.body });
  await flushPromises();
  newest().send("todo", full);
  await flushPromises();
  await app.findAll(".kit-row button")[1]?.trigger("click");
  await flushPromises();
  const sheet = app.find("[role=dialog]");
  const focused = document.activeElement;
  assert.equal(focused?.tagName, "H2");

  await reconnect(newest);
  assert.match(sheet.text(), /Connecting….*First free day/s);
  assert.equal(sheet.find(".band-0").exists(), false);
  assert.equal(sheet.attributes("inert"), undefined);
  assert.ok(document.activeElement === focused);

  newest().send("todo", full);
  await flushPromises();
  assert.doesNotMatch(sheet.text(), /Connecting…/);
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
  await app.findAll(".kit-row button")[1]?.trigger("click");

  newest().fail();
  await vi.advanceTimersByTimeAsync(60_999);
  assert.match(app.find("[role=dialog]").text(), /First free day/);
  assert.match(app.text(), /Could not reconnect after 3 retries/);

  await vi.advanceTimersByTimeAsync(1);
  assert.doesNotMatch(app.text(), /Harbor|First free day/);
  assert.match(app.text(), /Sign in/);
  assert.equal(app.find("[role=dialog]").exists(), false);
});

const ROW = /Harbor/;

/** The next session check stays pending until resolve or reject is called. */
async function openWithRows() {
  const { promise, resolve, reject } = Promise.withResolvers<Response>();
  fakeMac({ [CHECK]: [signedIn(), promise] });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();
  newest().send("todo", list);
  await flushPromises();
  assert.match(app.text(), ROW);

  return { app, newest, resolve, reject };
}

async function leaveAndReturn() {
  const { app, newest, ...answer } = await openWithRows();

  await show("hidden");
  assert.equal(newest().readyState, FakeStream.CLOSED);
  assert.equal(app.text(), "Connecting…");
  await show("visible");
  assert.equal(app.text(), "Connecting…");
  assert.equal(FakeStream.all.length, 1);

  return { app, newest, ...answer };
}

test("a return shows new rows only once the Mac confirms the session", async () => {
  const { app, newest, resolve } = await leaveAndReturn();

  resolve(signedIn());
  await flushPromises();
  assert.equal(FakeStream.all.length, 2);
  assert.equal(app.find("nav").exists(), true);
  assert.doesNotMatch(app.text(), ROW);

  newest().send("todo", list);
  await flushPromises();
  assert.match(app.text(), ROW);
});

test("a return to an ended session shows the sign-in without rows", async () => {
  const { app, resolve } = await leaveAndReturn();

  resolve(signedOut());
  await flushPromises();
  assert.equal(app.find("nav").exists(), false);
  assert.match(app.text(), /Sign in/);
  assert.equal(FakeStream.all.length, 1);
});

test("a return without a network says so and shows no rows", async () => {
  const { app, reject } = await leaveAndReturn();

  reject(new Error("offline"));
  await flushPromises();
  assert.equal(app.find("nav").exists(), false);
  assert.match(app.text(), /The Mac does not answer/);
  assert.equal(FakeStream.all.length, 1);
});

test("a page from the back cache holds no rows", async () => {
  const { app } = await openWithRows();

  dispatchEvent(new Event("pagehide"));
  await flushPromises();
  assert.equal(app.text(), "Connecting…");
  dispatchEvent(new Event("pageshow"));
  await flushPromises();
  assert.equal(app.text(), "Connecting…");
});

test("a lock-out shows the sign-in at once", async () => {
  fakeMac({ [CHECK]: [signedIn(), "silent"] });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();

  newest().send("locked");
  await app.vm.$nextTick();
  assert.equal(app.find("nav").exists(), false);
  assert.match(app.text(), /Sign in/);
  assert.equal(newest().readyState, FakeStream.CLOSED);
});
