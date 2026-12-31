import App from "#app/App.vue";
import KitScreen from "#app/kit/KitScreen.vue";
import { fakeMac, fakePasskeys, json, signedIn, signedOut } from "#test/fakeMac.ts";
import { fakeStreams } from "#test/fakeStream.ts";
import { full as fullSafety } from "#test/safety/sample.ts";
import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

const CHECK = "/api/session";

enableAutoUnmount(afterEach);
afterEach(() => vi.restoreAllMocks());

async function openAt(address: string, replies: Parameters<typeof fakeMac>[0]) {
  history.replaceState(null, "", address);
  fakeStreams();
  fakePasskeys();
  const mac = fakeMac(replies);
  const app = mount(App);
  await flushPromises();

  async function press(text: string) {
    await app
      .findAll("button")
      .find((one) => one.text().includes(text))
      ?.trigger("click");
    await flushPromises();
  }

  return { app, mac, press, title: () => app.findComponent(KitScreen).props("title") };
}

async function show(state: DocumentVisibilityState) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  document.dispatchEvent(new Event("visibilitychange"));
  await flushPromises();
}

test.each([
  ["/", "To do", "/todo"],
  ["/todo", "To do", "/todo"],
  ["/agents", "Agents", "/agents"],
  ["/prs", "PRs", "/prs"],
  ["/machine", "Machine", "/machine"],
  ["/safety", "Safety", "/safety"],
  ["/pair", "To do", "/todo"],
])("a signed-in browser at %s sees %s", async (address, title, shown) => {
  const page = await openAt(address, {
    [CHECK]: [signedIn()],
    "/api/safety": [json(fullSafety)],
  });

  assert.equal(page.title(), title);
  assert.equal(location.pathname, shown);
  assert.equal(page.mac.sent("/api/safety").length, address === "/safety" ? 1 : 0);
});

test("a tab change moves the address and a return keeps the tab", async () => {
  const page = await openAt("/", { [CHECK]: [signedIn(), signedIn()] });

  await page.press("Agents");
  assert.equal(location.pathname, "/agents");

  await show("hidden");
  await show("visible");
  assert.equal(page.title(), "Agents");
});

test("/pair opens the pairing form, which leaves the address when it closes", async () => {
  const page = await openAt("/pair", {
    [CHECK]: [signedOut()],
    "/auth": [json({ publicKey: {} }), json(null)],
  });
  assert.equal(page.title(), "Pair this device");

  await page.press("Back to sign in");
  assert.equal(location.pathname, "/");
  await page.press("Pair this device");
  assert.equal(location.pathname, "/pair");

  await page.app.find("input").setValue("ABCD1234");
  await page.app.find("form").trigger("submit");
  await flushPromises();
  assert.equal(page.title(), "Sign in");
  assert.equal(location.pathname, "/");
});
