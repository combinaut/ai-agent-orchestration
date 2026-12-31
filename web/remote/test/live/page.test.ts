import App from "#app/App.vue";
import { fakeMac, signedIn, signedOut } from "#test/fakeMac.ts";
import { FakeStream, fakeStreams } from "#test/fakeStream.ts";
import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

const CHECK = "/api/session";
const list = { captured_utc: 0, merges: [{}], questions: [{}], stuck: [], omitted: 99 };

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
});

test("a hidden page has no stream, and a return asks for the session first", async () => {
  const mac = fakeMac({ [CHECK]: [signedIn(), signedIn(), signedOut()] });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();
  newest().send("todo", list);

  await show("hidden");
  assert.equal(newest().readyState, FakeStream.CLOSED);
  await show("visible");
  assert.equal(mac.sent(CHECK).length, 2);
  assert.equal(FakeStream.all.length, 2);

  await show("hidden");
  await show("visible");
  assert.equal(FakeStream.all.length, 2);
  assert.equal(app.find("nav").exists(), false);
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
