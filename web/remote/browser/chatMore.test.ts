import type { ChatItem } from "#app/types/ChatItem.ts";
import { LOOKS, onPhone, settled, type Setting, topOf } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const PAGE = ".kit-push-open .k-page";
const START = "The conversation starts here.";
/** The phone keeps 1,024 items and 1 Mi letters, and one earlier page over it. */
const MOST = { items: 1_024, letters: 1_024 * 1_024 };

const logOf = (count: number, letters: number): ChatItem[] =>
  Array.from({ length: count }, (_, at) => ({
    id: `n${at}`,
    kind: "Agent",
    text: `number ${at} `.padEnd(letters, "word "),
    call: null,
  }));

async function open(page: Page, mac: Mac, log: { items: ChatItem[]; pageSize: number }) {
  mac.chat.startLog(log.items, 5);
  mac.chat.pageSize = log.pageSize;
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await wordsOf(page, log.items.length - 1).waitFor(PATIENCE);
  await settled(page);
}

const wordsOf = (page: Page, at: number) =>
  page.locator(`.chat [data-item="n${at}"]`).filter({ hasText: `number ${at} ` });
const screensAbove = (page: Page) =>
  page.locator(PAGE).evaluate((box) => box.scrollTop / box.clientHeight);

/** Longer than the wait for a busy Mac. */
const QUIET_MS = 1_200;
/** A slow machine may take this long for one step. */
const PATIENCE = { timeout: 20_000 };

/** Waits until nothing is asked any more, and returns how often the phone has asked. */
async function quiet(page: Page, mac: Mac) {
  let asked = -1;

  while (asked !== mac.chat.asked) {
    asked = mac.chat.asked;
    // oxlint-disable-next-line no-await-in-loop
    await page.waitForTimeout(QUIET_MS);
  }

  return asked;
}

/** Waits for five screens of words above the view. */
async function filled(page: Page, mac: Mac) {
  await page.waitForFunction(
    (at) => {
      const box = document.querySelector(at);

      return box && box.scrollTop >= 5 * box.clientHeight;
    },
    PAGE,
    PATIENCE,
  );

  return quiet(page, mac);
}

const firstSeen = (page: Page) =>
  page.locator(PAGE).evaluate((box) => {
    const line =
      box.getBoundingClientRect().top + parseFloat(getComputedStyle(box).scrollPaddingTop);
    const part = [...box.querySelectorAll<HTMLElement>("[data-item]")].find(
      (one) => one.getBoundingClientRect().bottom > line + 1,
    );

    return Number(part?.dataset["item"]?.slice(1));
  });

const scrollToScreen = (page: Page, screens: number) =>
  page.locator(PAGE).evaluate((box, to) => box.scrollTo(0, to * box.clientHeight), screens);

async function fillsByItself(page: Page, mac: Mac) {
  await open(page, mac, { items: logOf(200, 600), pageSize: 3 });
  const asked = await filled(page, mac);
  const screens = await screensAbove(page);
  assert.ok(screens < 9, `${screens} screens`);

  await scrollToScreen(page, 3.5);
  assert.equal(await quiet(page, mac), asked);

  await scrollToScreen(page, 2.5);
  const seen = (await firstSeen(page)) + 1;
  const top = await topOf(wordsOf(page, seen));
  await filled(page, mac);
  assert.ok(Math.abs((await topOf(wordsOf(page, seen))) - top) <= 1.5, "the words jumped");
  assert.equal(mac.chat.overlaps, 0);
}

/** Turns the wheel until the start shows. The words seen only ever go up. */
async function wheelToStart(page: Page, step = 700) {
  await page.mouse.move(200, 400);
  const start = page.getByText(START);
  let seen = await firstSeen(page);
  let movedAt = performance.now();

  const isThere = async () => (await start.isVisible()) && (await screensAbove(page)) <= 0;

  /* oxlint-disable no-await-in-loop */
  while (!(await isThere())) {
    assert.ok(performance.now() - movedAt < PATIENCE.timeout, `stuck at ${seen}`);
    await page.mouse.wheel(0, -step);
    await page.waitForTimeout(30);
    const next = await firstSeen(page);
    assert.ok(next <= seen, `jumped from ${seen} to ${next}`);
    movedAt = next < seen ? performance.now() : movedAt;
    seen = next;
  }
  /* oxlint-enable no-await-in-loop */

  assert.equal(await firstSeen(page), 0);
}

async function scrollsToTheStart(page: Page, mac: Mac) {
  await open(page, mac, { items: logOf(120, 600), pageSize: 40 });
  await wheelToStart(page);
  assert.equal(await page.getByRole("button", { name: "Try again" }).count(), 0);
  assert.equal(mac.chat.overlaps, 0);
}

async function keepsTheBound(page: Page, mac: Mac) {
  const pageSize = 128;
  await open(page, mac, { items: logOf(1_200, 1_000), pageSize });
  await wheelToStart(page, 100_000);
  const sizes = await page
    .locator(".chat [data-item]")
    .evaluateAll((parts) => parts.map((part) => part.textContent.length));
  assert.ok(sizes.length <= MOST.items + pageSize, `${sizes.length} items`);
  const letters = sizes.reduce((sum, size) => sum + size, 0);
  assert.ok(letters <= MOST.letters + pageSize * 1_000, `${letters} letters`);
  assert.equal(await page.getByText("Newer steps are not shown here.").count(), 1);

  await page.getByRole("button", { name: "Jump to now" }).tap();
  await wordsOf(page, 1_199).waitFor(PATIENCE);
}

async function restsOutOfView(page: Page, mac: Mac) {
  await open(page, mac, { items: logOf(200, 600), pageSize: 5 });
  const asked = await filled(page, mac);
  await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pagehide")));
  await scrollToScreen(page, 1);
  assert.equal(await quiet(page, mac), asked);

  await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pageshow")));
  await page.locator(".chat:not(.kit-stale)").waitFor(PATIENCE);
  const back = await filled(page, mac);
  await page.locator(".kit-push-open .kit-push-back").tap();
  assert.equal(await quiet(page, mac), back);
}

async function triesAgain(page: Page, mac: Mac) {
  mac.chat.isBroken = true;
  await open(page, mac, { items: logOf(60, 600), pageSize: 40 });
  const again = page.getByRole("button", { name: "Try again" });
  await again.waitFor({ state: "attached", ...PATIENCE });
  const asked = await quiet(page, mac);
  await again.scrollIntoViewIfNeeded();
  assert.equal(await quiet(page, mac), asked, "it asks again without a tap");
  mac.chat.isBroken = false;
  const box = await again.boundingBox();
  assert.ok(box && box.height >= 44);
  await again.tap();
  await wordsOf(page, 20).waitFor({ state: "attached", ...PATIENCE });
  assert.equal(await again.count(), 0);
}

const CHECKS: { name: string; visit: (page: Page, mac: Mac) => Promise<void> }[] = [
  { name: "five screens fill, and again below three", visit: fillsByItself },
  { name: "a reader comes to the start without a tap", visit: scrollsToTheStart },
  { name: "a long conversation stays bounded", visit: keepsTheBound },
  { name: "a page out of view asks for nothing", visit: restsOutOfView },
  { name: "only an error needs a tap", visit: triesAgain },
];

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    const setting: Setting = { look, width: 390, colorScheme: "light", signedIn: true };
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const { name, visit } of CHECKS) {
      test(name, async () => {
        const faults = await onPhone(browser, setting, visit);
        // The browser logs each refusal of the Mac.
        assert.deepEqual(
          faults.filter((fault) => !/status of (?:429|503)/.test(fault)),
          [],
        );
      });
    }
  });
}
