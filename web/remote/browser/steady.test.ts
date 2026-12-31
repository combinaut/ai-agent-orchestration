import { leaveAndReturn, LOOKS, onPhone, type Setting, topOf } from "#browser/phone.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";

const PUSH_OPEN = ".kit-push-open";
const SHEET_OPEN = "[role=dialog]:not([inert])";

/** The pause of a quick finger. */
const BETWEEN_TAPS_MS = 120;

const settled = (page: Page) =>
  page.evaluate(() => Promise.all(document.getAnimations().map(({ finished }) => finished)));

async function middleOf(part: Locator) {
  const box = await part.boundingBox();
  assert.ok(box);

  return [box.x + box.width / 2, box.y + box.height / 2] as const;
}

async function doubleTap(page: Page, part: Locator) {
  const [x, y] = await middleOf(part);
  await page.touchscreen.tap(x, y);
  await page.waitForTimeout(BETWEEN_TAPS_MS);
  await page.touchscreen.tap(x, y);
}

/** Scrolls the list until a row lies at the height `y`. */
async function putRowAt(page: Page, y: number) {
  await page.locator("main .kit-under .k-page").evaluate((list, height) => {
    const rows = [...list.querySelectorAll(".kit-row button")];
    const row = rows.find((one) => one.getBoundingClientRect().top > height);
    const box = row?.getBoundingClientRect();
    list.scrollBy(0, box ? box.top + box.height / 2 - height : 0);
  }, y);
  const hit = await page.evaluate(
    (at) =>
      [...document.querySelectorAll("main .kit-under .kit-row button")].some((row) => {
        const { top, bottom } = row.getBoundingClientRect();
        return top < at && bottom > at;
      }),
    y,
  );
  assert.ok(hit, `no row at ${y}`);
}

async function openPage(page: Page, tab: string) {
  await page.getByRole("button", { name: tab, exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.locator(PUSH_OPEN).waitFor();
  await settled(page);
}

async function backTwice(page: Page) {
  await page.setViewportSize({ width: 390, height: 420 });
  await openPage(page, "Agents");
  const back = page.locator("button.kit-push-back");
  const [, y] = await middleOf(back);
  await putRowAt(page, y);
  await doubleTap(page, back);
  await page.waitForTimeout(600);
  assert.equal(await page.locator(PUSH_OPEN).count(), 0);
}

async function closeTwice(page: Page) {
  await page.setViewportSize({ width: 390, height: 500 });
  await page.locator(".kit-row button").first().tap();
  await page.locator(SHEET_OPEN).waitFor({ state: "attached" });
  await settled(page);
  const close = page.getByRole("button", { name: "Close" });
  const [, y] = await middleOf(close);
  await putRowAt(page, y);
  await doubleTap(page, close);
  await page.waitForTimeout(600);
  assert.equal(await page.locator(SHEET_OPEN).count(), 0);
}

async function rowTwice(page: Page) {
  await doubleTap(page, page.locator(".kit-row button").first());
  await page.waitForTimeout(600);
  assert.equal(await page.locator(SHEET_OPEN).count(), 1);
}

const DOUBLE_TAPS = [
  { name: "Back opens no row under it", visit: backTwice },
  { name: "Close opens no row under it", visit: closeTwice },
  { name: "a row leaves its sheet open", visit: rowTwice },
];

async function focusReturns(page: Page) {
  const row = page.locator(".kit-row button").nth(1);
  await row.tap();
  await page.locator(SHEET_OPEN).waitFor({ state: "attached" });
  await settled(page);
  await page.getByRole("button", { name: "Close" }).tap();
  await page.locator("[role=dialog][inert]").waitFor({ state: "attached" });
  assert.equal(await row.evaluate((one) => one === document.activeElement), true);
}

async function keepsPlace(page: Page, tab: string) {
  await page.setViewportSize({ width: 390, height: 420 });
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });
  await openPage(page, tab);
  const last = page.locator(".kit-push dl > *").last();
  const unscrolled = await topOf(last);
  await last.scrollIntoViewIfNeeded();
  const top = await topOf(last);
  assert.ok(top < unscrolled, "the page does not scroll");
  const { promise: held, resolve: release } = Promise.withResolvers<void>();
  await page.route("**/api/session", async (route) => {
    await held;
    await route.continue();
  });

  const text = await leaveAndReturn(page, 0);
  assert.ok(text.includes("Live updates paused."));
  const moved = (await topOf(last)) - top;
  assert.ok(Math.abs(moved) <= 1, `the page moved by ${moved}`);
  assert.equal(await page.locator(PUSH_OPEN).count(), 1);

  release();
  await page.locator(".kit-push .kit-banner").waitFor({ state: "detached" });
  const movedBack = (await topOf(last)) - top;
  assert.ok(Math.abs(movedBack) <= 1, `the page moved back by ${movedBack}`);
}

/** Playwright sends a moving finger only through the protocol of Chromium. */
async function swipeBack(page: Page) {
  await openPage(page, "Agents");
  const client = await page.context().newCDPSession(page);
  const touch = (type: "touchStart" | "touchMove" | "touchEnd", x?: number) =>
    client.send("Input.dispatchTouchEvent", {
      type,
      touchPoints: x === undefined ? [] : [{ x, y: 300 }],
    });
  await touch("touchStart", 12);

  for (let x = 24; x <= 252; x += 12) {
    // oxlint-disable-next-line no-await-in-loop
    await touch("touchMove", x);
  }

  await touch("touchEnd");
  await page.locator(PUSH_OPEN).waitFor({ state: "detached" });
}

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    const setting: Setting = { look, width: 390, colorScheme: "light", signedIn: true };
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    function check(name: string, visit: (page: Page) => Promise<void>) {
      test(name, async () => {
        const faults = await onPhone(browser, setting, async (page) => {
          await page.getByText("Merges to approve").waitFor();
          await visit(page);
        });
        assert.deepEqual(faults, []);
      });
    }

    for (const { name, visit } of DOUBLE_TAPS) {
      check(`a double tap on ${name}`, visit);
    }

    check("the focus goes back to the tapped row", focusReturns);

    for (const tab of ["Agents", "PRs"]) {
      check(`a return keeps the place on an open page of ${tab}`, (page) => keepsPlace(page, tab));
    }

    if (look === "android") {
      check("a swipe from the edge closes the page", swipeBack);
    }
  });
}
