import { type fakeMac, json, signedIn, signedOut } from "#test/fakeMac.ts";
import { FakeStream } from "#test/fakeStream.ts";
import { full, phone } from "#test/safety/sample.ts";
import { enableAutoUnmount, flushPromises } from "@vue/test-utils";
import { fakeWaits } from "#test/waits.ts";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";
import { openApp } from "#test/openApp.ts";
import { listOf } from "#test/selection.ts";

enableAutoUnmount(afterEach);
afterEach(() => vi.restoreAllMocks());

async function open(wide: boolean, replies: Parameters<typeof fakeMac>[0]) {
  const { app, newest } = await openApp(
    { "/api/session": [signedIn(), signedIn()], ...replies },
    { wide },
  );

  async function goTab(index: number) {
    if (!wide && index === 4) {
      await app.findAll("nav button")[3]?.trigger("click");
      await flushPromises();
      await app.findAll(".kit-row button")[1]?.trigger("click");
      await flushPromises();
      return;
    }

    await app.findAll("nav button")[index]?.trigger("click");
    await flushPromises();
  }

  return {
    app,
    newest,
    goTab,
    pick: (row: number) => app.findAll(`${listOf(app)} .kit-row button`)[row]?.trigger("click"),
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
  assert.doesNotMatch(page.app.find(".kit-push").text(), /Reconnecting…/);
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

type Opened = Awaited<ReturnType<typeof open>>;
const dotsOf = ({ app }: Opened) => app.findAll(".kit-mark-okay").length;

async function openIpad(page: Opened) {
  await page.goTab(4);
  await page.pick(1);
  assert.equal(dotsOf(page), 2);
}

async function hop() {
  const state = vi.spyOn(document, "visibilityState", "get");

  for (const next of ["hidden", "visible"] as const) {
    state.mockReturnValue(next);
    document.dispatchEvent(new Event("visibilitychange"));
  }

  await flushPromises();
}

test("a slow return to Safety keeps its rows without green dots until it is read again", async () => {
  const wait = fakeWaits();
  const { promise, resolve } = Promise.withResolvers<Response>();
  const { promise: safety, resolve: sendSafety } = Promise.withResolvers<Response>();
  const page = await open(false, {
    "/api/session": [signedIn(), promise],
    "/api/safety": [json(full), safety],
  });
  const dots = () => dotsOf(page);
  await openIpad(page);

  function assertMarkedAsOld(text: RegExp) {
    assert.match(page.rows(), /Studio iPad/);
    assert.match(page.sheet().text(), /Studio iPad/);
    assert.match(page.sheet().text(), text);
    assert.equal(dots(), 0);
  }

  await hop();
  assert.equal(dots(), 2);
  assert.doesNotMatch(page.sheet().text(), /Connecting…/);
  await wait(1_000);
  assertMarkedAsOld(/Connecting…/);
  assert.equal(vi.mocked(fetch).mock.calls.filter(([path]) => path === "/api/safety").length, 1);
  resolve(signedIn());
  await flushPromises();
  assertMarkedAsOld(/Connecting…/);
  sendSafety(json(full));
  await flushPromises();
  assert.equal(dots(), 2);
  assert.doesNotMatch(page.sheet().text(), /Connecting…/);
});

test("a failed reading of Safety keeps the old rows, marked, with a notice", async () => {
  const page = await open(false, { "/api/safety": [json(full), json(null, 500)] });
  await openIpad(page);
  await hop();
  assert.match(page.sheet().text(), /Could not update safety data\..*Studio iPad/s);
  assert.equal(dotsOf(page), 0);
});

test("a return to Safety without a network offers a reload beside the old rows", async () => {
  const page = await open(false, {
    "/api/session": [signedIn()],
    "/api/safety": [json(full)],
  });
  await page.goTab(4);
  await hop();
  assert.match(page.rows(), /Studio iPad/);
  assert.match(page.app.text(), /Paused until the Mac answers\..*Reload/s);
});
