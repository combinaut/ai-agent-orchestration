import { leaveAndReturn, LOOKS, onPhone, settled, type Setting, topOf } from "#browser/phone.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";

const PUSH_OPEN = ".kit-push-open";
const SHEET_OPEN = "[role=dialog]:not([inert])";

/** The pause of a quick finger. */
const BETWEEN_TAPS_MS = 120;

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
    const boxes = [...list.querySelectorAll(".kit-row")].map((row) => row.getBoundingClientRect());
    const box = boxes.find(({ bottom }) => bottom > height);
    list.scrollBy(0, box && box.top >= height ? box.top + box.height / 2 - height : 0);
  }, y);
  const hit = await page.evaluate(
    (at) =>
      [...document.querySelectorAll("main .kit-under .kit-row")].some((row) => {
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
  await page.locator(".kit-row > button").first().tap();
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
  await doubleTap(page, page.locator(".kit-row > button").first());
  await page.waitForTimeout(600);
  assert.equal(await page.locator(SHEET_OPEN).count(), 1);
}

const DOUBLE_TAPS = [
  { name: "Back opens no row under it", visit: backTwice },
  { name: "Close opens no row under it", visit: closeTwice },
  { name: "a row leaves its sheet open", visit: rowTwice },
];

async function focusReturns(page: Page) {
  const tab = page.getByRole("button", { name: "Agents" });
  await tab.tap();
  assert.equal(await tab.evaluate((one) => one.matches(":focus:not(:focus-visible)")), true);
  await page.getByRole("button", { name: /^To do/ }).tap();
  const row = page.locator(".kit-row > button").nth(1);
  await row.tap();
  await page.locator(SHEET_OPEN).waitFor({ state: "attached" });
  await settled(page);
  await page.getByRole("button", { name: "Close" }).tap();
  await page.locator("[role=dialog][inert]").waitFor({ state: "attached" });
  assert.equal(await row.evaluate((one) => one === document.activeElement), true);
}

async function keepsPlace(page: Page, tab: string, textSize: number) {
  await page.setViewportSize({ width: 390, height: 420 });
  await page.evaluate((size) => {
    document.documentElement.style.fontSize = `${size}%`;
  }, textSize);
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

  const shown = await leaveAndReturn(page, 0);
  assert.ok(!shown.includes("Connecting…"));
  const word = page.locator(".kit-push .kit-bar-state").getByText("Connecting…");
  await word.waitFor();
  const moved = (await topOf(last)) - top;
  assert.ok(Math.abs(moved) <= 1, `the page moved by ${moved}`);
  assert.equal(await page.locator(PUSH_OPEN).count(), 1);

  release();
  await word.waitFor({ state: "detached" });
  const movedBack = (await topOf(last)) - top;
  assert.ok(Math.abs(movedBack) <= 1, `the page moved back by ${movedBack}`);
}

/** The box of the visible words of a part. */
const wordsOf = (part: Locator) =>
  part.evaluate((one) => {
    const range = document.createRange();
    range.selectNodeContents(one);
    const { left, right: end, top, bottom } = range.getBoundingClientRect();
    const right = Math.min(end, one.getBoundingClientRect().right);

    return { left, right, top, bottom, end };
  });

type Box = Record<"left" | "right" | "top" | "bottom", number>;

const areApart = (one: Box, other: Box) =>
  one.left >= other.right ||
  one.right <= other.left ||
  one.top >= other.bottom ||
  one.bottom <= other.top;

const prefixWidth = (name: Locator) =>
  name.evaluate((title) => {
    const probe = document.createElement("span");
    probe.style.cssText = "position:absolute;white-space:nowrap;width:max-content";
    probe.textContent = "Coordi…";
    title.append(probe);
    const width = probe.getBoundingClientRect().width;
    probe.remove();
    return width;
  });

const connectingIn = (page: Page, place: string) =>
  page.locator(`${place} .kit-bar-state`).getByText("Connecting…").filter({ visible: true });

/** The name stays readable, uncovered and in place while a slow check shows its word. */
async function keepsName(page: Page, open: string, name: Locator) {
  const place = await wordsOf(name);
  if (open === PUSH_OPEN) {
    assert.equal(await name.textContent(), "Coordinator");
    assert.ok(place.right - place.left >= (await prefixWidth(name)), "Coordi… fits");
  } else {
    assert.equal(place.right, place.end, "the full name fits");
  }
  const { promise: held, resolve: release } = Promise.withResolvers<void>();
  await page.route("**/api/session", async (route) => {
    await held;
    await route.continue();
  });
  await leaveAndReturn(page, 0);
  const word = connectingIn(page, open);
  await word.waitFor();
  await settled(page);
  assert.deepEqual(await wordsOf(name), place);
  const label = await wordsOf(word);
  assert.ok(areApart(label, place), "the word covers the name");
  const card = page.locator(`${open} .kit-row, ${open} dl`).first();
  // The words of a conversation fade out under the bar.
  assert.ok(
    (await page.locator(`${open} .chat`).count()) === 1 || areApart(label, await wordsOf(card)),
    "the word covers the first card",
  );
  assert.ok(label.right <= 390 && label.left >= 0, "the word leaves the window");

  release();
  await word.waitFor({ state: "detached" });
  assert.deepEqual(await wordsOf(name), place);
}

const largeText = (page: Page) =>
  page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });

async function keepsAgentName(page: Page) {
  await largeText(page);
  await openPage(page, "Agents");
  await keepsName(page, PUSH_OPEN, page.locator(PAGE_NAME));
}

async function keepsTabName(page: Page) {
  await largeText(page);
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await keepsName(page, "main .kit-screen", page.locator("h1"));
}

async function keepsOwner(page: Page) {
  await largeText(page);
  await page.locator(".kit-row button").first().tap();
  await page.locator(SHEET_OPEN).waitFor({ state: "attached" });
  await settled(page);
  await keepsName(page, SHEET_OPEN, page.locator(`${SHEET_OPEN} .todo-from .wrap-anywhere`));
}

const NAMES = [
  { name: "a slow return at 200 % text keeps the name of an open agent", visit: keepsAgentName },
  { name: "a slow return at 200 % text keeps the name of a tab", visit: keepsTabName },
  { name: "a slow return at 200 % text keeps the owner on a To do sheet", visit: keepsOwner },
];

const RETURNS = [185, 200].map((size) => ({
  name: `a return keeps the place on an open page of PRs, text at ${size} %`,
  visit: (page: Page) => keepsPlace(page, "PRs", size),
}));

type Spot = [x: number, y: number];

/** Playwright sends a moving finger only through the protocol of Chromium. */
async function drag(page: Page, [from, to]: [from: Spot, to: Spot], stepMs = 0) {
  const client = await page.context().newCDPSession(page);
  const touch = (type: "touchStart" | "touchMove" | "touchEnd", spot?: Spot) =>
    client.send("Input.dispatchTouchEvent", {
      type,
      touchPoints: spot ? [{ x: spot[0], y: spot[1] }] : [],
    });
  await touch("touchStart", from);

  for (let step = 1; step <= 10; step += 1) {
    const at = (axis: 0 | 1) => from[axis] + ((to[axis] - from[axis]) * step) / 10;
    // oxlint-disable-next-line no-await-in-loop
    await touch("touchMove", [at(0), at(1)]);
    // oxlint-disable-next-line no-await-in-loop
    await page.waitForTimeout(stepMs);
  }

  await touch("touchEnd");
}

const isOpen = async (page: Page) => (await page.locator(PUSH_OPEN).count()) === 1;

async function swipeBack(page: Page) {
  await openPage(page, "Agents");
  await drag(page, [
    [12, 300],
    [252, 300],
  ]);
  await page.locator(PUSH_OPEN).waitFor({ state: "detached" });
}

async function swipeFromTheMiddle(page: Page) {
  await openPage(page, "Agents");
  await drag(
    page,
    [
      [150, 300],
      [190, 300],
    ],
    40,
  );
  await settled(page);
  assert.equal(await isOpen(page), true);
  assert.equal(await page.locator(".kit-push").getAttribute("style"), "");

  await drag(page, [
    [150, 300],
    [150, 180],
  ]);
  assert.equal(await isOpen(page), true);

  await drag(page, [
    [120, 300],
    [360, 300],
  ]);
  await page.locator(PUSH_OPEN).waitFor({ state: "detached" });
}

async function swipeToMore(page: Page) {
  await page.locator("nav button").last().tap();
  await page.getByRole("button", { name: /^Machine/ }).tap();
  await page.locator(PUSH_OPEN).waitFor();
  await settled(page);
  await drag(page, [
    [150, 300],
    [380, 300],
  ]);
  await page.locator(PUSH_OPEN).waitFor({ state: "detached" });
  assert.equal(await page.locator("h1").innerText(), "More");
}

async function openLongSheet(page: Page) {
  await page.setViewportSize({ width: 390, height: 420 });
  await largeText(page);
  await page.locator(".kit-row button").first().tap();
  await page.locator(SHEET_OPEN).waitFor({ state: "attached" });
  await settled(page);
}

async function dragSheet(page: Page) {
  await openLongSheet(page);
  const scrolled = () => page.locator(".kit-sheet-body").evaluate((body) => body.scrollTop);

  await drag(
    page,
    [
      [150, 350],
      [150, 200],
    ],
    20,
  );
  assert.ok((await scrolled()) > 0);
  await drag(
    page,
    [
      [150, 200],
      [150, 215],
    ],
    20,
  );
  assert.equal(await page.locator(SHEET_OPEN).count(), 1);

  await page.locator(".kit-sheet-body").evaluate((body) => body.scrollTo(0, 0));
  await drag(page, [
    [150, 100],
    [150, 390],
  ]);
  await page.locator("[role=dialog][inert]").waitFor({ state: "attached" });
}

const DRAGS = [
  { name: "a swipe from the edge closes the page", visit: swipeBack },
  {
    name: "a swipe from the middle closes the page, a short one does not",
    visit: swipeFromTheMiddle,
  },
  { name: "a swipe goes from Machine to More", visit: swipeToMore },
  { name: "long content scrolls before the sheet follows the finger", visit: dragSheet },
];

async function tapOpenTab(page: Page) {
  await page.setViewportSize({ width: 390, height: 420 });
  await openPage(page, "Agents");
  const tab = page.getByRole("button", { name: "Agents", exact: true });
  const list = page.locator(LIST);
  await list.evaluate((part) => part.scrollTo(0, 60));
  await tab.tap();
  await page.locator(PUSH_OPEN).waitFor({ state: "detached" });
  assert.equal(await list.evaluate((part) => part.scrollTop), 60);
  await tab.tap();
  assert.equal(await list.evaluate((part) => part.scrollTop), 0);
}

const LIST = "main .kit-screen .k-page";
const OPEN_PAGE = `${PUSH_OPEN} .k-page`;
const PAGE_NAME = `${PUSH_OPEN} h2.kit-bar-title`;

function scrollTo(page: Page, part: string, top: number) {
  return page.locator(part).evaluate((box, to) => {
    box.scrollTo(0, to);
    return box.scrollTop;
  }, top);
}

const placeOf = (page: Page, part: string) => page.locator(part).evaluate((box) => box.scrollTop);

async function tabsKeepPages(page: Page) {
  await page.setViewportSize({ width: 390, height: 300 });
  const tab = (name: string) => page.getByRole("button", { name, exact: true });
  const more = page.getByRole("button", { name: /^More/ });
  await tab("PRs").tap();
  assert.equal(await scrollTo(page, LIST, 50), 50);

  await openPage(page, "Agents");
  const name = await page.locator(PAGE_NAME).textContent();
  assert.equal(await scrollTo(page, LIST, 70), 70);
  assert.equal(await scrollTo(page, OPEN_PAGE, 30), 30);

  await tab("PRs").tap();
  assert.equal(await page.locator(PUSH_OPEN).count(), 0);
  assert.equal(await placeOf(page, LIST), 50);

  await tab("Agents").tap();
  assert.equal(await page.locator(PAGE_NAME).textContent(), name);
  assert.equal(await placeOf(page, OPEN_PAGE), 30);

  await page.locator("button.kit-push-back").tap();
  await page.locator(PUSH_OPEN).waitFor({ state: "detached" });
  assert.equal(await placeOf(page, LIST), 70);

  await more.tap();
  await page.getByRole("button", { name: /^Machine/ }).tap();
  await page.locator(PUSH_OPEN).waitFor();
  await tab("PRs").tap();
  await more.tap();
  assert.equal(await page.locator(PAGE_NAME).textContent(), "Machine");
}

const edgeColors = (page: Page) =>
  page.evaluate(() =>
    ["html", "body", "#app", ".kit-app"].map((name) => {
      const part = document.querySelector(name);
      return part ? getComputedStyle(part).backgroundColor : name;
    }),
  );

async function edgesFollow(page: Page) {
  const light = await edgeColors(page);
  assert.equal(new Set(light).size, 1);
  await page.locator(".kit-row button").first().tap();
  await page.locator(SHEET_OPEN).waitFor({ state: "attached" });
  const dimmed = await edgeColors(page);
  assert.equal(new Set(dimmed).size, 1);
  assert.notEqual(dimmed[0], light[0]);

  const beforeDark = await page.evaluate(() => document.body.style.backgroundColor);
  await page.emulateMedia({ colorScheme: "dark" });
  await page.waitForFunction((old) => document.body.style.backgroundColor !== old, beforeDark);
  const dark = await edgeColors(page);
  assert.equal(new Set(dark).size, 1);
  assert.notEqual(dark[0], dimmed[0]);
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
          await page.getByText("1 for later").waitFor();
          await visit(page);
        });
        assert.deepEqual(faults, []);
      });
    }

    for (const { name, visit } of DOUBLE_TAPS) {
      check(`a double tap on ${name}`, visit);
    }

    check("the focus goes back to the tapped row", focusReturns);

    for (const { name, visit } of [...RETURNS, ...NAMES]) {
      check(name, visit);
    }

    for (const { name, visit } of look === "android" ? DRAGS : []) {
      check(name, visit);
    }

    check("the edges take the color of a dimmed page and of a dark phone", edgesFollow);
    check("a tap on the open tab closes its page, then goes to the top", tapOpenTab);
    check("each tab keeps its open page and its scroll place", tabsKeepPages);
  });
}
