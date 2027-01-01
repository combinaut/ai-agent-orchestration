import { hiddenTabs } from "#browser/looks.ts";
import { isWide, LOOKS, onPhone, settled, type Setting } from "#browser/phone.ts";
import { LONG_TEXT } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";

const PHONE = { width: 844, height: 390 };
const UPRIGHT = { width: 390, height: 844 };
const IPAD = { width: 820, height: 1180 };
const SIZES = [
  PHONE,
  { width: 874, height: 402 },
  { width: 932, height: 430 },
  { width: 956, height: 440 },
  { width: 667, height: 375 },
  IPAD,
  { width: 1180, height: 820 },
  { width: 1440, height: 900 },
];
const CAMERA_PX = 62;
const SHEET = "[role=dialog]:not([inert])";
const LIST = "main .kit-under .k-page";
const PUSH = ".kit-push-open .k-page";

async function boxOf(part: Locator) {
  const box = await part.boundingBox();
  assert.ok(box);

  return { ...box, right: box.x + box.width, bottom: box.y + box.height };
}

/** Sets the insets that an iPhone reports when it is held sideways. */
async function sideways(page: Page) {
  await page.getByText("snoozed on Mac").waitFor();
  await page.locator(".safe-areas").evaluateAll((parts, camera) => {
    for (const part of parts) {
      if (part instanceof HTMLElement) {
        part.style.setProperty("--k-safe-area-left", `${camera}px`);
        part.style.setProperty("--k-safe-area-right", `${camera}px`);
        part.style.setProperty("--k-safe-area-bottom", "20px");
      }
    }
  }, CAMERA_PX);
}

async function countHalves(page: Page, size: (typeof SIZES)[number]) {
  await page.getByText("snoozed on Mac").waitFor();
  assert.equal(await page.locator(".kit-detail").count(), isWide(size) ? 1 : 0);
  const { width } = await boxOf(page.locator("main"));
  assert.equal(width === size.width, !isWide(size));
}

function checkColumn({ x, right, width }: { x: number; right: number; width: number }) {
  assert.ok(Math.abs(x + right - PHONE.width) <= 2, `not centred: ${x} to ${right}`);
  assert.ok(x >= CAMERA_PX, `under the camera: ${x}`);
  const share = width / PHONE.width;
  assert.ok(share > 0.7 && share < 0.8, `share of the width: ${share}`);
}

async function checkCentred(part: Locator) {
  const { x, right } = await boxOf(part);
  assert.ok(Math.abs(x + right - PHONE.width) <= 2, `not centred: ${x} to ${right}`);
}

async function checkTabs(page: Page) {
  await checkCentred(page.locator(".kit-tabs-in"));
  const { y, height } = await boxOf(page.locator(".kit-tabs-in"));
  assert.ok(y >= PHONE.height - 72 && height <= 48, `tabs from ${y}, ${height} px high`);
  assert.deepEqual(await hiddenTabs(page), []);

  for (const name of [/^To do has open items$/, /^Agents$/, /^PRs$/, /^More/]) {
    // oxlint-disable-next-line no-await-in-loop
    assert.equal(await page.locator("nav").getByRole("button", { name }).count(), 1, `${name}`);
  }

  const widths = await page
    .locator(".kit-tab-label")
    .evaluateAll((labels) => labels.map((label) => label.getBoundingClientRect().width));
  assert.deepEqual(widths, [1, 1, 1, 1]);
  assert.equal(await page.locator("nav .kit-alert-dot").count(), 2);
}

async function visitColumn(page: Page) {
  await sideways(page);
  checkColumn(await boxOf(page.locator(".todo-card")));
  await checkCentred(page.locator("h1"));
  await checkTabs(page);

  await page.locator(".todo-card button").tap();
  await settled(page);
  checkColumn(await boxOf(page.locator(`${SHEET} .kit-sheet-card`)));
  await page.keyboard.press("Escape");

  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(`${LIST} .kit-row button`).first().tap();
  await settled(page);
  await checkCentred(page.locator(".kit-push-open .kit-bar-names"));
  checkColumn(await boxOf(page.locator(`${PUSH} .kit-facts`).first()));
}

async function seeTwoEntries(page: Page) {
  await sideways(page);
  const card = await boxOf(page.locator(".todo-card"));
  const next = await boxOf(page.locator(`${LIST} .k-list .kit-row`).first());
  const tabs = await boxOf(page.locator(".kit-tabs-in"));
  assert.ok(card.bottom < tabs.y, `the first entry ends at ${card.bottom}`);
  assert.ok(next.y + 24 <= tabs.y, `the next entry starts at ${next.y}, the tabs at ${tabs.y}`);
}

async function countLines(page: Page) {
  await sideways(page);
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });
  const lines = await page.locator(".todo-title").evaluate((title) => {
    return title.getBoundingClientRect().height / parseFloat(getComputedStyle(title).lineHeight);
  });
  assert.equal(Math.round(lines), 3);
}

/** The text of the first row below the bar. */
const firstRow = (page: Page, scroller: string, parts: string) =>
  page.locator(scroller).evaluate((list, rows) => {
    const bar = parseFloat(getComputedStyle(list).scrollPaddingTop) || 0;
    const line = list.getBoundingClientRect().top + bar + 2;
    return [...list.querySelectorAll(rows)].find((row) => row.getBoundingClientRect().bottom > line)
      ?.textContent;
  }, parts);

/** The share of a long text that lies above the top of the sheet. */
const shareRead = (page: Page) =>
  page.locator(`${SHEET} .kit-sheet-body`).evaluate((body) => {
    const title = body.querySelector("h2")?.getBoundingClientRect();
    return title ? (body.getBoundingClientRect().top - title.top) / title.height : NaN;
  });

async function turnList(page: Page) {
  await page.setViewportSize({ width: 390, height: 500 });
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.getByText("Other agents").waitFor();
  await page.locator(LIST).evaluate((list) => list.scrollBy(0, 150));
  await settled(page);
  const first = await firstRow(page, LIST, ".kit-row");
  await page.setViewportSize(PHONE);
  await page.waitForTimeout(200);
  assert.equal(await firstRow(page, LIST, ".kit-row"), first);
  assert.equal(await page.locator("h1").innerText(), "Agents");
}

async function turnEntry(page: Page) {
  await page.getByText("snoozed on Mac").waitFor();
  await page.locator(".todo-card button").tap();
  await settled(page);
  await page.setViewportSize({ width: 390, height: 500 });
  await page.locator(`${SHEET} .kit-sheet-body`).evaluate((body) => body.scrollBy(0, 300));
  await page.waitForTimeout(100);
  const first = await shareRead(page);
  assert.ok(first > 0.2, `read before the turn: ${first}`);

  for (const size of [PHONE, { width: 390, height: 500 }]) {
    // oxlint-disable-next-line no-await-in-loop
    await page.setViewportSize(size);
    // oxlint-disable-next-line no-await-in-loop
    await page.waitForTimeout(200);
    // oxlint-disable-next-line no-await-in-loop
    const now = await shareRead(page);
    assert.ok(Math.abs(now - first) < 0.05, `read ${first} before the turn, ${now} after`);
  }
}

const TEXTS = [
  { name: "upright", size: UPRIGHT, place: SHEET },
  { name: "sideways", size: PHONE, place: SHEET },
  { name: "on an iPad", size: IPAD, place: ".kit-detail" },
];

const fontOf = (part: Locator) =>
  part.evaluate((one) => {
    const { fontSize, fontWeight } = getComputedStyle(one);
    return {
      fontWeight,
      size: parseFloat(fontSize) / parseFloat(getComputedStyle(document.body).fontSize),
    };
  });

async function readText(page: Page, { place }: (typeof TEXTS)[number]) {
  await page.getByText("snoozed on Mac").waitFor();
  await page.locator(".todo-card button").tap();
  const whole = page.locator(place).getByText(LONG_TEXT, { exact: true });
  assert.deepEqual(await fontOf(whole), { fontWeight: "400", size: 1 });
  if (place === SHEET) {
    await page.keyboard.press("Escape");
    await page.locator("[role=dialog][inert]").waitFor({ state: "attached" });
  }
  await page.getByRole("button", { name: /dock-tests/ }).tap();
  const short = page.locator(place).getByRole("heading", { name: "dock-tests" });
  assert.equal((await fontOf(short)).fontWeight, "700");
}

interface Check {
  name: string;
  size?: typeof PHONE;
  mode?: Setting["mode"];
  visit: (page: Page) => Promise<void>;
}

const CHECKS: Check[] = [
  { name: "sideways all parts are centred and clear of the camera", visit: visitColumn },
  { name: "sideways the first entry and the start of the next are visible", visit: seeTwoEntries },
  {
    name: "sideways the start of the next entry is visible below a long title",
    mode: "long",
    visit: seeTwoEntries,
  },
  { name: "sideways a card shows three lines of a long title", mode: "long", visit: countLines },
  {
    name: "a turned phone keeps the tab and the place in its list",
    size: UPRIGHT,
    visit: turnList,
  },
  {
    name: "a turned phone keeps the open entry and the place in its text",
    mode: "long",
    size: UPRIGHT,
    visit: turnEntry,
  },
  ...SIZES.map((size) => ({
    name: `${size.width}x${size.height} shows ${isWide(size) ? "two halves" : "one column"}`,
    size,
    visit: (page: Page) => countHalves(page, size),
  })),
  ...TEXTS.map((text) => ({
    name: `a whole text has the reading size ${text.name}`,
    mode: "long",
    size: text.size,
    visit: (page: Page) => readText(page, text),
  })),
];

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const { name, size = PHONE, mode, visit } of CHECKS) {
      test(name, async () => {
        const setting = { look, ...size, mode, colorScheme: "dark", signedIn: true } as const;
        assert.deepEqual(await onPhone(browser, setting, visit), []);
      });
    }
  });
}
