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
  await wordsOf(page, log.items.length - 1).waitFor();
  await settled(page);
}

const wordsOf = (page: Page, at: number) =>
  page.locator(`.chat [data-item="n${at}"]`).filter({ hasText: `number ${at} ` });
const screensAbove = (page: Page) =>
  page.locator(PAGE).evaluate((box) => box.scrollTop / box.clientHeight);

/** Waits until no page comes any more. */
async function filled(page: Page, mac: Mac) {
  let asked = -1;

  while (asked !== mac.chat.asked.length) {
    asked = mac.chat.asked.length;
    // oxlint-disable-next-line no-await-in-loop
    await page.waitForTimeout(400);
  }

  return asked;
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
  await open(page, mac, { items: logOf(200, 600), pageSize: 5 });
  const asked = await filled(page, mac);
  assert.ok(asked >= 2);
  const screens = await screensAbove(page);
  assert.ok(screens >= 5 && screens < 9, `${screens} screens`);
  assert.equal(mac.chat.overlaps, 0);

  await scrollToScreen(page, 3.5);
  assert.equal(await filled(page, mac), asked);

  await scrollToScreen(page, 2.5);
  const seen = (await firstSeen(page)) + 1;
  const top = await topOf(wordsOf(page, seen));
  assert.ok((await filled(page, mac)) > asked);
  assert.ok(Math.abs((await topOf(wordsOf(page, seen))) - top) <= 1.5, "the words jumped");
  assert.ok((await screensAbove(page)) >= 5);
}

/** Turns the wheel until the start shows. The words seen only ever go up. */
async function wheelToStart(page: Page, step = 700) {
  await page.mouse.move(200, 400);
  const start = page.getByText(START);
  const ends = performance.now() + 30_000;
  let seen = await firstSeen(page);

  const isThere = async () => (await start.isVisible()) && (await screensAbove(page)) <= 0;

  // oxlint-disable-next-line no-await-in-loop
  while (!(await isThere())) {
    assert.ok(performance.now() < ends, `stuck at ${seen}`);
    // oxlint-disable-next-line no-await-in-loop
    await page.mouse.wheel(0, -step);
    // oxlint-disable-next-line no-await-in-loop
    await page.waitForTimeout(30);
    // oxlint-disable-next-line no-await-in-loop
    const next = await firstSeen(page);
    assert.ok(next <= seen, `jumped from ${seen} to ${next}`);
    seen = next;
  }

  assert.equal(seen, 0);
}

async function scrollsToTheStart(page: Page, mac: Mac) {
  await open(page, mac, { items: logOf(200, 600), pageSize: 40 });
  await wheelToStart(page);
  assert.equal(await page.getByRole("button", { name: "Try again" }).count(), 0);
}

async function keepsTheBound(page: Page, mac: Mac) {
  const pageSize = 120;
  await open(page, mac, { items: logOf(1_500, 1_000), pageSize });
  await wheelToStart(page, 6_000);
  const sizes = await page
    .locator(".chat [data-item]")
    .evaluateAll((parts) => parts.map((part) => part.textContent.length));
  assert.ok(sizes.length <= MOST.items + pageSize, `${sizes.length} items`);
  const letters = sizes.reduce((sum, size) => sum + size, 0);
  assert.ok(letters <= MOST.letters + pageSize * 1_000, `${letters} letters`);
  assert.equal(await page.getByText("Newer steps are not shown here.").count(), 1);

  await page.getByRole("button", { name: "Jump to now" }).tap();
  await wordsOf(page, 1_499).waitFor();
}

async function restsOutOfView(page: Page, mac: Mac) {
  await open(page, mac, { items: logOf(200, 600), pageSize: 5 });
  const asked = await filled(page, mac);
  await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pagehide")));
  await scrollToScreen(page, 1);
  assert.equal(await filled(page, mac), asked);

  await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pageshow")));
  await page.locator(".chat:not(.kit-stale)").waitFor();
  const back = await filled(page, mac);
  assert.ok(back > asked);
  await page.locator(".kit-push-open .kit-push-back").tap();
  assert.equal(await filled(page, mac), back);
}

async function triesAgain(page: Page, mac: Mac) {
  mac.chat.isBroken = true;
  await open(page, mac, { items: logOf(60, 600), pageSize: 40 });
  assert.equal(await filled(page, mac), 1);
  const again = page.getByRole("button", { name: "Try again" });
  mac.chat.isBroken = false;
  await again.scrollIntoViewIfNeeded();
  const box = await again.boundingBox();
  assert.ok(box && box.height >= 44);
  await again.tap();
  await wordsOf(page, 20).waitFor({ state: "attached" });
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
