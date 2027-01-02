import { cutOff, drawnContrast, hiddenTabs, underInset } from "#browser/looks.ts";
import { LOOKS, onPhone, settled, type Setting, skip } from "#browser/phone.ts";
import { LONG_OWNER, LONG_TEXT, LONG_TITLE } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const ACTIVITY = "/api/activity";
const TABS = ["Agents", "PRs", "Machine", "Safety"];
const MORE_SCREENS = new Set(["Machine", "Safety"]);

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name }).first();
const scripted = (page: Page, name: string | RegExp) =>
  button(page, name).evaluate((part: HTMLElement) => part.click());

const listOf = (tab: string) => (MORE_SCREENS.has(tab) ? ".kit-push" : ".kit-screen");

async function openTab(page: Page, tab: string) {
  if (MORE_SCREENS.has(tab) && (await page.locator("nav button").count()) === 4) {
    await page.locator("nav button").last().click();
    await button(page, new RegExp(`^${tab}`)).click();
    return;
  }

  await button(page, tab).click();
}

function countActivity(page: Page) {
  let count = 0;
  page.on("request", (request) => {
    count += new URL(request.url()).pathname === ACTIVITY ? 1 : 0;
  });

  return () => count;
}

/** Opening the page is use, so the pause after that report has to pass first. */
async function afterOpening(page: Page, posts: () => number) {
  await page.getByText("1 for later").waitFor();
  await skip(page, 61_000);

  return posts();
}

const TOUCHES = [
  { part: "a tab", before: [], name: "Agents", shows: "Other agents" },
  { part: "a row", before: [], name: /date picker/, shows: "First free day" },
  { part: "Close", before: [/date picker/], name: "Close", shows: "1 for later" },
  { part: "Sign out", before: [/^More/, /^Safety/], name: "Sign out", shows: "Remote app is on" },
];

async function touchOnce(page: Page, { before: steps, name, shows }: (typeof TOUCHES)[number]) {
  const posts = countActivity(page);
  const opening = await afterOpening(page, posts);

  for (const step of steps) {
    // oxlint-disable-next-line no-await-in-loop
    await scripted(page, step);
  }

  await button(page, name).waitFor();
  assert.equal(posts(), opening);
  const sent = page.waitForRequest(`**${ACTIVITY}`);
  await button(page, name).tap();
  await sent;
  await page.getByText(shows).first().waitFor({ state: "attached" });
  assert.equal(posts(), opening + 1);
}

const INPUTS = [
  { name: "a wheel", act: (page: Page) => page.mouse.wheel(0, 40) },
  { name: "a key", act: (page: Page) => page.keyboard.press("ArrowDown") },
];

async function readOn(page: Page, act: (page: Page) => Promise<void>) {
  const posts = countActivity(page);
  const opening = await afterOpening(page, posts);
  await page.evaluate(() => document.querySelector("main .k-page")?.scrollBy(0, 80));
  await page.mouse.move(195, 400);
  assert.equal(posts(), opening);
  const sent = page.waitForRequest(`**${ACTIVITY}`);
  await act(page);
  await sent;
  assert.equal(posts(), opening + 1);
}

async function touchTwice(page: Page) {
  const posts = countActivity(page);
  const opening = await afterOpening(page, posts);
  await scripted(page, "PRs");
  await page.getByText("Ready for you").waitFor();
  assert.equal(posts(), opening);

  await button(page, "Agents").tap();
  await page.getByText("Other agents").waitFor();
  await page.locator("nav button").last().tap();
  await page.getByText("Devices, session, activity log").first().waitFor();
  assert.equal(posts(), opening + 1);
}

const large = (page: Page) =>
  page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });

const READERS = [
  { name: "upright", width: 390, height: 844, size: 100 },
  { name: "upright at 200 %", width: 390, height: 844, size: 200 },
  { name: "in landscape", width: 844, height: 390, size: 100 },
  { name: "in landscape at 200 %", width: 844, height: 390, size: 200 },
];

async function readToTheEnd(page: Page, { width, height, size }: (typeof READERS)[number]) {
  await page.setViewportSize({ width, height });
  await page.evaluate((percent) => {
    document.documentElement.style.fontSize = `${percent}%`;
  }, size);
  const card = page.locator(".todo-card");
  await card.locator("> button").tap();
  assert.ok(!(await card.innerText()).includes(LONG_TEXT), "the list keeps the short title");
  const text = page.locator("[role=dialog]:not([inert])").getByText(LONG_TEXT, { exact: true });
  await text.waitFor();
  await settled(page);
  const isReached = await text.evaluate((part) => {
    part.scrollIntoView({ block: "end" });
    const words = document.createRange();
    words.selectNodeContents(part);
    const end = [...words.getClientRects()].findLast((line) => line.width > 1);

    return end && part.contains(document.elementFromPoint(end.right - 2, end.top + end.height / 2));
  });
  assert.equal(isReached, true);
  assert.deepEqual(await cutOff(page), []);
}

const PUSH_SCREENS = new Set(["Agents", "PRs"]);

async function readLongDetails(page: Page) {
  await page.getByText("1 for later").waitFor();
  await large(page);
  const sheet = page.getByRole("dialog");

  await page
    .locator(".kit-row", { hasText: LONG_TITLE.trim() })
    .first()
    .locator("> button")
    .click();
  await sheet.locator(".todo-btn").last().click({ trial: true });
  await sheet.getByRole("button", { name: "Close" }).click();
  await button(page, "PRs").click();
  await page.locator(".kit-row button").first().click();
  const push = page.locator(".kit-push");
  await push.getByRole("link", { name: "Open on GitHub" }).click({ trial: true });
  await push.locator("button.kit-push-back").click();
  await page.locator(".kit-push[inert]").waitFor({ state: "attached" });
}

async function readsLongOwner(page: Page) {
  await page.getByRole("button", { name: "About this agent" }).click();
  const facts = page.getByRole("dialog");
  await facts.getByText(`Worker of ${LONG_OWNER}`, { exact: true }).waitFor();
  await settled(page);
  assert.deepEqual(await cutOff(page), [], "facts");
  await facts.getByRole("button", { name: "Close" }).click();
  await page.locator("[role=dialog][inert]").waitFor({ state: "attached" });
}

async function findsNoCut(page: Page, tab: string) {
  await openTab(page, tab);
  await page
    .locator(`${listOf(tab)} .kit-row button`)
    .last()
    .click();

  if (PUSH_SCREENS.has(tab)) {
    const push = page.locator(".kit-push");
    await settled(page);
    if (tab === "Agents") {
      await readsLongOwner(page);
    }
    assert.deepEqual(await cutOff(page), [], tab);
    await push.locator("button.kit-push-back").click();
    await page.locator(".kit-push[inert]").waitFor({ state: "attached" });
  } else {
    assert.deepEqual(await cutOff(page), [], tab);
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
    await page.locator("[role=dialog][inert]").waitFor({ state: "attached" });
  }

  assert.deepEqual(await cutOff(page), [], tab);
}

async function visitNarrow(page: Page) {
  await page.getByText("1 for later").waitFor();
  const todo = page.locator("nav button").first();
  assert.doesNotMatch(await todo.innerText(), /\d/);
  assert.ok(await todo.locator(".kit-alert-dot").isVisible());
  assert.deepEqual(await hiddenTabs(page), []);

  for (const tab of TABS) {
    // oxlint-disable-next-line no-await-in-loop
    await findsNoCut(page, tab);
  }
}

async function loseFiles(page: Page) {
  await page.getByText("Other agents").waitFor();
  await page.route(/app\.(js|css)$/, (route) => route.abort());
  await page.reload();
  await page.getByText("Connecting…").waitFor();
  assert.equal(await page.locator(".kit-shape").count(), 2);
  await page.unroute(/app\.(js|css)$/);
  await page.getByRole("link", { name: "Reload" }).tap();
  await page.getByText("Other agents").waitFor();
  assert.equal(new URL(page.url()).pathname, "/agents");
}

async function openWithoutMotion(page: Page) {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.getByText("1 for later").waitFor();
  const times = await page
    .locator("[role=dialog] > *, .kit-push")
    .evaluateAll((parts) => parts.map((part) => getComputedStyle(part).transitionDuration));
  assert.deepEqual(times, ["0s", "0s", "0s"]);
}

async function visitWithNotch(page: Page) {
  await page.setViewportSize({ width: 844, height: 390 });
  await page.getByText("1 for later").waitFor();
  await page.locator(".safe-areas").evaluateAll((parts) => {
    for (const part of parts) {
      if (part instanceof HTMLElement) {
        part.style.setProperty("--k-safe-area-left", "44px");
      }
    }
  });
  assert.deepEqual(await underInset(page, 44), []);

  for (const tab of TABS) {
    // oxlint-disable-next-line no-await-in-loop
    await openTab(page, tab);
    // oxlint-disable-next-line no-await-in-loop
    await page
      .locator(`${listOf(tab)} .kit-row`)
      .first()
      .waitFor();
    // oxlint-disable-next-line no-await-in-loop
    assert.deepEqual(await underInset(page, 44), [], tab);
  }
}

async function readActiveTab(page: Page, look: Setting["look"]) {
  await page.getByText("1 for later").waitFor();
  const word = page.locator("nav").getByText("To do", { exact: true });
  const contrast = await drawnContrast(
    page,
    look === "ios" ? page.locator("nav .kit-tab-on .kit-tab-icon") : word,
  );
  assert.ok(contrast >= 4.5, `contrast ${contrast.toFixed(2)}`);
}

function testTouches(look: Setting["look"], browser: () => Browser) {
  const setting = { look, width: 390, colorScheme: "light", signedIn: true } as const;
  for (const touch of TOUCHES) {
    test(`one touch of ${touch.part} tells the Mac once`, async () => {
      const faults = await onPhone(browser(), setting, (page) => touchOnce(page, touch));
      assert.deepEqual(faults, []);
    });
  }

  for (const { name, act } of INPUTS) {
    test(`${name} tells the Mac, a scripted scroll does not`, async () => {
      const faults = await onPhone(browser(), setting, (page) => readOn(page, act));
      assert.deepEqual(faults, []);
    });
  }
}

function testReaders(look: Setting["look"], browser: () => Browser) {
  const long = { look, width: 390, colorScheme: "light", signedIn: true, mode: "long" } as const;
  for (const reader of READERS) {
    test(`an open To do entry can be read to its end ${reader.name}`, async () => {
      const faults = await onPhone(browser(), long, (page) => readToTheEnd(page, reader));
      assert.deepEqual(faults, []);
    });
  }
}

function testContrast(look: Setting["look"], browser: () => Browser) {
  if (look === "android") {
    test("dark Android row arrows have at least 3:1 contrast", async () => {
      const setting = { look, width: 390, colorScheme: "dark", signedIn: true } as const;
      await onPhone(browser(), setting, async (page) => {
        const arrow = page.locator(".todo-item svg.opacity-20").first();
        await arrow.waitFor();
        const ratio = await drawnContrast(page, arrow);
        assert.ok(ratio >= 3, `arrow contrast ${ratio.toFixed(2)}`);
      });
    });
  }

  for (const colorScheme of ["light", "dark"] as const) {
    test(`the active tab is readable in ${colorScheme}`, async () => {
      const setting = { look, width: 390, colorScheme, signedIn: true };
      // Playwright's own screenshot style is refused by the CSP and shows up as a fault in WebKit.
      await onPhone(browser(), setting, (page) => readActiveTab(page, look));
    });
  }
}

function testLostFiles(look: Setting["look"], browser: () => Browser) {
  test("a page that lost its files offers a reload of the same address", async () => {
    const agents = {
      look,
      width: 390,
      colorScheme: "light",
      signedIn: true,
      address: "/agents",
    } as const;
    const faults = await onPhone(browser(), agents, loseFiles);
    assert.deepEqual(
      faults.filter((fault) => !/Failed to load resource|app\.(js|css)/.test(fault)),
      [],
    );
  });
}

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    const setting = { look, width: 390, colorScheme: "light", signedIn: true } as const;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    testTouches(look, () => browser);

    test("a scripted click tells nothing, two touches of tabs tell once", async () => {
      assert.deepEqual(await onPhone(browser, setting, touchTwice), []);
    });

    test("a long title at double size leaves all details and Close in reach", async () => {
      const long = { ...setting, mode: "long" } as const;
      assert.deepEqual(await onPhone(browser, long, readLongDetails), []);
    });

    testReaders(look, () => browser);

    test("the longest names and tab dots fit in 320 px", async () => {
      const long = { ...setting, mode: "long", width: 320 } as const;
      assert.deepEqual(await onPhone(browser, long, visitNarrow), []);
    });

    testLostFiles(look, () => browser);

    test("the sheet does not slide with reduced motion", async () => {
      assert.deepEqual(await onPhone(browser, setting, openWithoutMotion), []);
    });

    testContrast(look, () => browser);

    test("no text runs under the notch", async () => {
      assert.deepEqual(await onPhone(browser, setting, visitWithNotch), []);
    });
  });
}
