import { isWide, LOOKS, onPhone, settled, type Setting } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const VIEWS = [
  { width: 393, height: 852, size: "100%" },
  { width: 393, height: 852, size: "310%" },
  { width: 1180, height: 820, size: "100%" },
  { width: 1180, height: 820, size: "310%" },
];
const SPINNER = ".chat .chat-wait";

async function openAgent(page: Page, size = "100%") {
  await page.evaluate((fontSize) => {
    document.documentElement.style.fontSize = fontSize;
  }, size);
  await page.getByRole("button", { name: "Agents", exact: true }).first().tap();
  await page.locator(".kit-row button").first().tap();
  await page.locator(".chat-now").waitFor({ state: "attached" });
  await settled(page);
}

/** How far the spinner is from the middle of the room that the page leaves for words. */
const offOf = (page: Page) =>
  page.locator(SPINNER).evaluate((spinner) => {
    const box = spinner.closest(".k-page") ?? spinner;
    const { paddingTop, paddingBottom } = getComputedStyle(box);
    const room = box.getBoundingClientRect();
    const { x, y, width, height } = spinner.getBoundingClientRect();
    const head = box.querySelector(".kit-detail-head")?.getBoundingClientRect();
    const top = head?.bottom ?? room.top + parseFloat(paddingTop);
    const say = box.querySelector(".chat-say-box")?.getBoundingClientRect();
    // The jump button has a gap of 10 px above the box.
    const bottom = say ? say.top - 10 : room.bottom - parseFloat(paddingBottom);

    return {
      x: Math.abs(x + width / 2 - (room.left + room.right) / 2),
      y: Math.abs(y + height / 2 - (top + bottom) / 2),
      over: box.scrollHeight - box.clientHeight,
    };
  });

const centres = (setting: Setting, size: string) => async (page: Page, mac: Mac) => {
  mac.chat.isSlow = true;
  await openAgent(page, size);
  const { x, y, over } = await offOf(page);
  assert.ok(x <= 1 && y <= 1 && over <= 0, `${x} ${y} ${over}`);
  assert.equal(await page.locator(".chat-now .sr-only").textContent(), "Loading…");

  mac.chat.send();
  await page.locator(".chat-mine").first().waitFor({ state: "attached" });
  mac.chat.drop();
  await page.locator(SPINNER).waitFor({ state: "attached" });
  assert.ok((await offOf(page)).x > (isWide(setting) ? 100 : 50));
};

/** The newest window holds only steps that are not shown. */
async function findsTheWords(page: Page, mac: Mac) {
  const { items } = mac.chat.page;
  mac.chat.startLog(items, 0);
  await openAgent(page);
  await page.locator(`[data-item="${items[0]?.id}"]`).waitFor({ state: "attached" });
  assert.equal(await page.locator(SPINNER).count(), 0);
}

async function saysThatNothingCame(page: Page, mac: Mac) {
  const full = mac.chat.page;
  mac.chat.page = { ...full, items: [], before: null };
  await openAgent(page);
  await page.getByText("No messages have come yet.").waitFor({ timeout: 10_000 });
  assert.equal(await page.locator(SPINNER).count(), 0);
  await page.getByRole("button", { name: "Try again" }).tap();
  await page.locator(SPINNER).waitFor();
  mac.chat.send(full);
  await page.locator(".chat-mine").first().waitFor({ state: "attached" });
}

for (const look of ["ios", "android"] as const) {
  describe(look, { concurrency: 3 }, () => {
    let browser: Browser;
    const phone: Setting = { look, width: 393, height: 852, colorScheme: "light", signedIn: true };
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const { size, ...view } of VIEWS) {
      test(`the first spinner stands in the middle, ${view.width} px, ${size}`, async () => {
        const setting = { ...phone, ...view };
        assert.deepEqual(await onPhone(browser, setting, centres(setting, size)), []);
      });
    }

    test("words behind a window of hidden steps load", async () => {
      assert.deepEqual(await onPhone(browser, phone, findsTheWords), []);
    });

    test("an empty conversation ends in words and a button", async () => {
      assert.deepEqual(await onPhone(browser, phone, saysThatNothingCame), []);
    });
  });
}
