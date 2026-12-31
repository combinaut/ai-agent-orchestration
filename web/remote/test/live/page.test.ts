import App from "#app/App.vue";
import { fakeMac, signedIn, signedOut } from "#test/fakeMac.ts";
import { FakeStream, fakeStreams } from "#test/fakeStream.ts";
import { full as fullPrs } from "#test/prs/sample.ts";
import { empty, full } from "#test/todo/sample.ts";
import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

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

  vi.useFakeTimers();
  newest().fail();
  await vi.advanceTimersByTimeAsync(1_500);
  vi.useRealTimers();
  newest().send("todo", list);
  await flushPromises();
  assert.doesNotMatch(app.text(), /✓/);
  assert.match(app.text(), /Connecting…/);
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
