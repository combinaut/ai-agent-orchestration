import App from "#app/App.vue";
import { fakeMac, json, signedIn, signedOut } from "#test/fakeMac.ts";
import { FakeStream, fakeStreams } from "#test/fakeStream.ts";
import { full, phone } from "#test/safety/sample.ts";
import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
afterEach(() => vi.unstubAllGlobals());

async function open(wide: boolean, replies: Parameters<typeof fakeMac>[0]) {
  vi.stubGlobal("matchMedia", () => Object.assign(new EventTarget(), { matches: wide }));
  fakeMac({ "/api/session": [signedIn(), signedIn()], ...replies });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();

  async function goTab(index: number) {
    await app.findAll("nav button")[index]?.trigger("click");
    await flushPromises();
  }

  return {
    app,
    newest,
    goTab,
    pick: (row: number) => app.findAll(".kit-row button")[row]?.trigger("click"),
    rows: () =>
      app
        .findAll(".kit-row")
        .map((row) => row.text())
        .join(),
    detail: () => app.find("section h2").text(),
    sheet: () => app.find("[role=dialog]"),
  };
}

test("Safety loads from GET /api/safety, retries on failure, and locks on 401", async () => {
  const page = await open(false, {
    "/api/session": [signedIn(), signedOut()],
    "/api/safety": ["silent", json(null, 500), json(full), json(null, 401)],
  });

  await page.goTab(4);
  assert.match(page.app.text(), /Loading safety status…/);

  await page.goTab(0);
  await page.goTab(4);
  assert.match(page.app.text(), /Could not load safety data\./);

  const retry = page.app.findAll("button").find((one) => one.text().includes("Try again"));
  assert.ok(retry);
  await retry.trigger("click");
  await flushPromises();
  assert.match(page.app.text(), /Work iPhone.*Studio iPad/s);

  await page.goTab(0);
  await page.goTab(4);
  assert.equal(page.app.find("nav").exists(), false);
  assert.match(page.app.text(), /Sign in/);
});

test("Safety still loads independently when the live stream is down", async () => {
  const page = await open(false, {
    "/api/safety": [json(full)],
  });

  page.newest().fail(FakeStream.CLOSED);
  await flushPromises();

  await page.goTab(4);
  assert.match(page.app.text(), /Work iPhone.*Remote app is on.*Signed in/s);
  assert.doesNotMatch(page.app.text(), /Reconnecting…/);
});

test("a gone device leaves the list, and a tab return resets the selection", async () => {
  const onlyPhone = { ...full, devices: [phone] };
  const narrow = await open(false, { "/api/safety": [json(full), json(onlyPhone)] });
  await narrow.goTab(4);
  await narrow.pick(1);
  assert.equal(narrow.sheet().attributes("inert"), undefined);
  assert.match(narrow.sheet().text(), /Studio iPad/);

  await narrow.goTab(0);
  await narrow.goTab(4);
  assert.doesNotMatch(narrow.rows(), /Studio iPad/);
  assert.notEqual(narrow.sheet().attributes("inert"), undefined);

  const wide = await open(true, {
    "/api/session": [signedIn(), signedIn(), signedOut()],
    "/api/safety": [json(full), json(onlyPhone)],
  });
  await wide.goTab(4);
  assert.equal(wide.detail(), "Safety overview");

  await wide.pick(1);
  assert.equal(wide.detail(), "Studio iPad");

  await wide.goTab(0);
  await wide.goTab(4);
  assert.doesNotMatch(wide.rows(), /Studio iPad/);
  assert.equal(wide.detail(), "Safety overview");
});
