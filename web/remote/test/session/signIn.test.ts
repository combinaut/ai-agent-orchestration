import { type fakeMac, fakePasskeys, json, signedIn, signedOut } from "#test/fakeMac.ts";
import { full } from "#test/todo/sample.ts";
import { enableAutoUnmount, flushPromises } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";
import { openApp } from "#test/openApp.ts";

const CHECK = "/api/session";
const START = { publicKey: {} };

enableAutoUnmount(afterEach);
afterEach(() => vi.restoreAllMocks());

async function open(replies: Parameters<typeof fakeMac>[0], answer = true) {
  fakePasskeys(answer);
  const { app, mac, newest } = await openApp(replies);

  async function press(text: string) {
    const button = app.findAll("button").find((one) => one.text().includes(text));
    assert.ok(button, `no button ${text}`);
    await button.trigger("click");
    await flushPromises();
  }

  return { app, mac, newest, press };
}

async function typeCode({ app, press }: Awaited<ReturnType<typeof open>>) {
  await press("Pair this device");
  await app.find("input").setValue("ABCD1234");
  await app.find("form").trigger("submit");
  await flushPromises();
}

test("a passkey signs in and shows the five screens", async () => {
  const page = await open({
    [CHECK]: [signedOut(), signedIn()],
    "/auth": [json(START), json(null)],
  });

  await page.press("Sign in");
  assert.deepEqual(
    page.mac.sent("/auth").map((call) => call.body),
    ["login", { verify: "key" }],
  );
  assert.equal(page.app.findAll("nav button").length, 5);
});

test("a cancelled passkey says so and lets the person try again", async () => {
  const page = await open({ [CHECK]: [signedOut()], "/auth": [json(START)] }, false);

  await page.press("Sign in");
  assert.match(page.app.text(), /Could not sign in\. Try again\./);
  assert.equal(page.app.find("button").attributes("disabled"), undefined);
});

test("a sign-in that ends while the page is hidden shows no data before its own stream", async () => {
  const { promise, resolve } = Promise.withResolvers<Response>();
  const page = await open({
    [CHECK]: [signedOut(), signedIn(), "silent"],
    "/auth": [json(START), promise],
  });
  const state = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");

  await page.press("Sign in");
  document.dispatchEvent(new Event("visibilitychange"));
  resolve(json(null));
  await flushPromises();
  assert.equal(page.app.find("nav").exists(), true);

  state.mockReturnValue("visible");
  document.dispatchEvent(new Event("visibilitychange"));
  await flushPromises();
  assert.equal(page.app.find("nav").exists(), true);
  assert.equal(page.app.find(".kit-shape").exists(), true);
  assert.equal(page.app.find(".kit-banner").exists(), false);
  assert.equal(page.app.find(".kit-row").exists(), false);
});

test("a button is off while its request runs", async () => {
  const page = await open({ [CHECK]: [signedOut()], "/auth": ["silent"] });

  await page.press("Sign in");
  assert.notEqual(page.app.find("button").attributes("disabled"), undefined);
});

test("pairing makes a passkey, forgets the code and goes to the sign-in", async () => {
  const { promise, resolve } = Promise.withResolvers<Response>();
  const page = await open({ [CHECK]: [signedOut()], "/auth": [json(START), promise] });

  await typeCode(page);
  assert.equal(page.app.find("input").element.value, "");
  resolve(json(null));
  await flushPromises();
  assert.deepEqual(
    page.mac.sent("/auth").map((call) => call.body),
    [{ pair: "ABCD1234" }, { register: "key" }],
  );
  assert.match(page.app.text(), /This device is paired\. Now sign in\./);
  assert.equal(page.app.find("nav").exists(), false);
});

test("going back to the sign-in forgets the code", async () => {
  const page = await open({ [CHECK]: [signedOut()] });

  await page.press("Pair this device");
  await page.app.find("input").setValue("ABCD1234");
  await page.press("Back to sign in");
  await page.press("Pair this device");
  assert.equal(page.app.find("input").element.value, "");
});

test("a wrong code stays in the field", async () => {
  const wrong = await open({ [CHECK]: [signedOut()], "/auth": [json(null, 403)] });
  await typeCode(wrong);
  assert.match(wrong.app.text(), /Check the code and try again/);
  assert.equal(wrong.app.find("input").element.value, "ABCD1234");

  await wrong.press("Back to sign in");
  await wrong.press("Pair this device");
  assert.doesNotMatch(wrong.app.text(), /Check the code and try again/);
});

test("a used code leaves the field", async () => {
  const used = await open({ [CHECK]: [signedOut()], "/auth": [json(START)] }, false);
  await typeCode(used);
  assert.match(used.app.text(), /This code is used up/);
  assert.equal(used.app.find("input").element.value, "");

  await used.press("Back to sign in");
  await used.press("Pair this device");
  assert.doesNotMatch(used.app.text(), /This code is used up/);
});

test("leaving the sign-in form clears its error", async () => {
  const page = await open({ [CHECK]: [signedOut()], "/auth": [json(START)] }, false);

  await page.press("Sign in");
  assert.match(page.app.text(), /Could not sign in/);
  await page.press("Pair this device");
  await page.press("Back to sign in");
  assert.doesNotMatch(page.app.text(), /Could not sign in/);
});

test("a failed sign-out says how to switch off, a good one locks the page", async () => {
  const page = await open({
    [CHECK]: [signedIn(), signedOut()],
    "/signout": [json(null, 503), json(null)],
  });

  await page.press("Safety");
  await page.press("Sign out");
  assert.match(page.app.text(), /Could not sign out\. Try again, or run orch remote off/);
  page.newest().send("todo", full);
  await flushPromises();
  assert.match(page.app.text(), /Could not sign out/);

  await page.press("Sign out");
  assert.equal(page.app.find("nav").exists(), false);
  assert.match(page.app.text(), /Sign in/);
});

test("a Mac that does not answer can be asked again", async () => {
  const page = await open({ [CHECK]: [new Error("offline"), signedIn()] });
  assert.match(page.app.text(), /The Mac does not answer/);

  await page.press("Try again");
  assert.equal(page.app.find("nav").exists(), true);
});

test("signing in waits for the end of a session check, and a new check for the sign-in", async () => {
  const { promise, resolve } = Promise.withResolvers<Response>();
  const page = await open({ [CHECK]: [new Error("offline"), promise], "/auth": ["silent"] });
  const off = () =>
    page.app.findAll("button").map((one) => one.attributes("disabled") !== undefined);

  await page.press("Try again");
  await page.press("Sign in");
  assert.deepEqual(off(), [true, true, true]);
  assert.equal(page.mac.sent("/auth").length, 0);

  resolve(json(null, 503));
  await flushPromises();
  assert.deepEqual(off(), [false, false, false]);

  await page.press("Sign in");
  assert.equal(page.mac.sent("/auth").length, 1);
  await page.press("Try again");
  assert.equal(page.mac.sent(CHECK).length, 2);
});
