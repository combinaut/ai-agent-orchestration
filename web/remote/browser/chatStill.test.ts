import type { ChatItem } from "#app/types/ChatItem.ts";
import { LOOKS, onPhone, settled, type Setting } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const PAGE = ".kit-push-open .k-page";
const STILL_MS = 5_000;
const STEP_MS = 250;

interface Work {
  writes: number;
  reads: number;
  shrinks: number;
}

const said = (at: number, text = "word ".repeat(at % 30)): ChatItem => ({
  id: `n${at}`,
  kind: "Agent",
  text: `number ${at} ${text}`,
  call: null,
});
const logOf = (count: number) => Array.from({ length: count }, (_, at) => said(at));
const scrollTo = (page: Page, share: number) =>
  page.locator(PAGE).evaluate((box, to) => {
    box.scrollTop = to * box.scrollHeight;
  }, share);
const leftOf = (page: Page) =>
  page.locator(PAGE).evaluate((box) => box.scrollHeight - box.clientHeight - box.scrollTop);
const jump = (page: Page) => page.getByRole("button", { name: "Jump to now" });

/** Letters of an odd size give each part a height with a fraction. */
async function open(page: Page, mac: Mac, { items, shown }: { items: ChatItem[]; shown: number }) {
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "16.37px";
  });
  mac.chat.startLog(items, shown);
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.locator(`[data-item=${items.at(-1)?.id}]`).waitFor();
  await settled(page);
  await page.waitForTimeout(500);
}

/** Counts what scripts write to the place of the page, the boxes they measure, and how often it gets shorter. */
const count = (page: Page) =>
  page.locator(PAGE).evaluate((box) => {
    const work = { writes: 0, reads: 0, shrinks: 0 };
    const place = Object.getOwnPropertyDescriptor(Element.prototype, "scrollTop");
    const { getBoundingClientRect } = Element.prototype;
    let height = box.scrollHeight;
    Object.assign(window, { work });
    Object.defineProperty(box, "scrollTop", {
      configurable: true,
      get: () => place?.get?.call(box),
      set(to) {
        work.writes += 1;
        place?.set?.call(box, to);
      },
    });
    Element.prototype.getBoundingClientRect = function measured() {
      work.reads += 1;

      return getBoundingClientRect.call(this);
    };
    new ResizeObserver(() => {
      work.shrinks += box.scrollHeight < height ? 1 : 0;
      height = box.scrollHeight;
    }).observe(box.querySelector(".chat") ?? box);
  });
const workOf = (page: Page) => page.evaluate(() => Reflect.get(window, "work") as Work);

/** The state changes all the time, and the words of the last message when the page does not follow. */
const standsStill = (share: number) => async (page: Page, mac: Mac) => {
  const items = logOf(300);
  await open(page, mac, { items, shown: 300 });
  await scrollTo(page, share);
  await page.waitForTimeout(300);
  await count(page);

  for (let step = 0; step < STILL_MS / STEP_MS; step += 1) {
    const last = said(299, "more ".repeat(share === 1 ? 29 : 29 + 9 * step));
    mac.chat.send({ items: [...items.slice(0, -1), last], status: `step ${step}` });
    // oxlint-disable-next-line no-await-in-loop
    await page.waitForTimeout(STEP_MS);
  }

  await page.locator(".chat-now-text", { hasText: "step 19" }).waitFor({ state: "attached" });
  assert.equal((await workOf(page)).writes, 0);
  assert.equal(await jump(page).count(), share === 1 ? 0 : 1);
  await scrollTo(page, 1);
  await jump(page).waitFor({ state: "detached" });
};

/** Each message of the Mac begins behind the end of the last one. */
async function losesNothingOfABusyAgent(page: Page, mac: Mac) {
  const items = logOf(400);
  await open(page, mac, { items, shown: 15 });
  await count(page);

  for (const isReading of [false, true]) {
    /* oxlint-disable no-await-in-loop */
    if (isReading) {
      await scrollTo(page, 0.5);
      await jump(page).waitFor();
    }

    for (let step = 0; step < 3; step += 1) {
      items.push(...Array.from({ length: 30 }, (_, at) => said(items.length + at)));
      mac.chat.startLog(items, 15);
      mac.chat.send();
      await page.locator(`[data-item=${items.at(-1)?.id}]`).waitFor({ state: "attached" });
      await page.waitForTimeout(1_000);
    }
    /* oxlint-enable no-await-in-loop */
  }

  assert.equal((await workOf(page)).shrinks, 0);
  assert.equal(await page.getByText("Newer steps are not shown here.").count(), 0);
  await scrollTo(page, 1);
  await jump(page).waitFor({ state: "detached" });
}

const numbersOf = (page: Page) =>
  page
    .locator(`${PAGE} [data-item]`)
    .evaluateAll((parts) => parts.map((part) => Number(part.getAttribute("data-item")?.slice(1))));

/** More than three pages come between two messages. */
async function keepsTheWayBack(page: Page, mac: Mac) {
  const items = logOf(1_399);
  await open(page, mac, { items: items.slice(0, 100), shown: 100 });
  mac.chat.pageSize = 400;
  mac.chat.startLog(items, 100);
  mac.chat.send();
  await page.locator("[data-item=n1398]").waitFor({ state: "attached" });
  const seen = new Set<number>();
  const start = page.getByText("The conversation starts here.");

  /* oxlint-disable no-await-in-loop */
  for (let step = 0; step < 60 && !(seen.has(0) && (await start.count()) > 0); step += 1) {
    const numbers = await numbersOf(page);
    assert.deepEqual(
      numbers,
      numbers.map((_, at) => (numbers[0] ?? 0) + at),
    );
    numbers.forEach((number) => seen.add(number));
    await scrollTo(page, 0);
    await page.waitForTimeout(250);
  }
  /* oxlint-enable no-await-in-loop */

  assert.equal(seen.size, items.length);
}

async function yieldsToAFinger(page: Page, mac: Mac) {
  const items = logOf(60);
  await open(page, mac, { items, shown: 60 });
  await count(page);
  const touch = (type: string, touches: number) =>
    page
      .locator(PAGE)
      .evaluate(
        (box, [name, fingers]) =>
          box.dispatchEvent(
            Object.assign(new Event(name), { touches: Array.from({ length: fingers }) }),
          ),
        [type, touches] as const,
      );
  await touch("touchstart", 1);
  mac.chat.send({ items: [...items, said(60), said(61)] });
  await page.locator("[data-item=n61]").waitFor({ state: "attached" });
  await page.waitForTimeout(300);
  assert.equal((await workOf(page)).writes, 0);
  assert.equal(await jump(page).count(), 0);
  await touch("touchend", 0);
  await page.waitForTimeout(100);
  assert.ok((await leftOf(page)) <= 1);
}

/** The most boxes that are measured for one scroll event in a conversation of this length. */
async function readsPerScroll(page: Page, mac: Mac, length: number) {
  await open(page, mac, { items: logOf(length), shown: length });
  await count(page);
  const reads: number[] = [];

  for (const share of [0.3, 0.7, 0.5, 0.9, 0.6]) {
    /* oxlint-disable no-await-in-loop */
    const { reads: from } = await workOf(page);
    await scrollTo(page, share);
    await page.waitForTimeout(100);
    reads.push((await workOf(page)).reads - from);
    /* oxlint-enable no-await-in-loop */
  }

  return Math.max(...reads);
}

const measuresFewBoxes = (length: number) => async (page: Page, mac: Mac) => {
  const reads = await readsPerScroll(page, mac, length);
  assert.ok(reads > 0 && reads <= 30, `${reads} boxes`);
};

const CHECKS = {
  "no script moves a page that stands at its end": standsStill(1),
  "no script moves a page that stands in the middle": standsStill(0.5),
  "the words of a busy agent go on without a gap": losesNothingOfABusyAgent,
  "a gap of more than three pages keeps the way back": keepsTheWayBack,
  "nothing moves the page under a finger": yieldsToAFinger,
  "a scroll measures few of 50 items": measuresFewBoxes(50),
  "a scroll measures few of 500 items": measuresFewBoxes(500),
};

for (const look of ["ios", "android"] as const) {
  describe(look, { concurrency: 3 }, () => {
    let browser: Browser;
    const phone = { width: 402, height: 874, scale: 3, colorScheme: "light" } as const;
    const setting: Setting = { look, ...phone, signedIn: true };
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const [name, visit] of Object.entries(CHECKS)) {
      test(name, async () => {
        const faults = await onPhone(browser, setting, visit);
        // The browser logs each refusal of the Mac.
        assert.deepEqual(
          faults.filter((fault) => !fault.includes("status of 429")),
          [],
        );
      });
    }
  });
}
