import {
  arrowOffsets,
  brightness,
  cutOff,
  githubLineGap,
  hiddenTabs,
  pickedRowGap,
} from "#browser/looks.ts";
import { LOOKS, onPhone, type Setting } from "#browser/phone.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const WIDTHS = [390, 820];
const SCHEMES = ["light", "dark"] as const;

async function checkLook(page: Page, dark: boolean) {
  const { backgrounds, titles } = await brightness(page);
  const right = (light: number) => (dark ? light < 0.3 : light > 0.7);

  assert.ok(backgrounds.length > 0);
  assert.deepEqual(
    backgrounds.filter((light) => !right(light)),
    [],
  );
  assert.deepEqual(titles.filter(right), []);
  assert.deepEqual(await cutOff(page), []);
}

async function openRow(page: Page, { width, colorScheme }: Setting, { row, detail }: ScreenCheck) {
  await page.getByRole("button", { name: row }).click();

  if (width < 700) {
    const sheet = page.getByRole("dialog");
    await sheet.getByText(detail, { exact: true }).click();
    await checkLook(page, colorScheme === "dark");
    await page.keyboard.press("Escape");
    await page.locator("[role=dialog][inert]").waitFor({ state: "attached" });
  } else {
    await page.locator("section").getByText(detail, { exact: true }).waitFor();
  }
}

async function checkFrameDetails(page: Page, { width }: Setting) {
  const offsets = await arrowOffsets(page);
  assert.ok(offsets.length > 0 && offsets.every((gap) => gap <= 3), `arrow gaps: ${offsets}`);

  if (width >= 700) {
    assert.ok((await pickedRowGap(page)) <= 2);
    const gap = await githubLineGap(page);
    assert.ok(gap >= 0 && gap <= 4, `GitHub label gap: ${gap}`);
  }
}

async function visitScreen(page: Page, setting: Setting, screen: ScreenCheck) {
  if (screen.tab) {
    await page.getByRole("button", { name: screen.tab, exact: true }).click();
  }

  await page.getByText(screen.ready).waitFor();
  await checkLook(page, setting.colorScheme === "dark");
  await openRow(page, setting, screen);
}

interface ScreenCheck {
  tab?: string;
  ready: string;
  row: RegExp;
  detail: string;
}

const SCREENS: ScreenCheck[] = [
  { ready: "Merges to approve", row: /date picker/, detail: "First free day" },
  { tab: "Agents", ready: "Architects and their workers", row: /tide/, detail: "Worker of Harbor" },
  { tab: "PRs", ready: "Open pull requests", row: /Keep the theme/, detail: "Open on GitHub" },
  { tab: "Machine", ready: "Background watchers", row: /Swap/, detail: "Normal pressure" },
  { tab: "Safety", ready: "Remote app is on", row: /Studio iPad/, detail: "2026-12-10" },
];

async function visitAllScreens(page: Page, setting: Setting) {
  await page.getByText("Merges to approve").waitFor();
  assert.equal(await page.locator("nav button").count(), 5);
  assert.deepEqual(await hiddenTabs(page), []);
  await checkFrameDetails(page, setting);

  await SCREENS.reduce(
    (chain, screen) => chain.then(() => visitScreen(page, setting, screen)),
    Promise.resolve(),
  );
}

async function visitLargeText(page: Page) {
  await page.getByText("Merges to approve").waitFor();
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });
  assert.deepEqual(await hiddenTabs(page), []);
  assert.deepEqual(await cutOff(page), []);

  const last = page.getByText("snoozed on Mac");
  await last.scrollIntoViewIfNeeded();
  const [text, tabs] = [await last.boundingBox(), await page.locator("nav").boundingBox()];
  assert.ok(text && tabs && text.y + text.height <= tabs.y);
}

async function visitSignIn(page: Page, { colorScheme }: Setting) {
  const button = page.getByRole("button", { name: "Sign in" });
  await button.waitFor();
  const radius = await button.evaluate((el) => parseFloat(getComputedStyle(el).borderRadius));
  assert.ok(radius >= 20, `sign-in radius ${radius}`);

  await page.getByRole("button", { name: "Pair this device" }).click();
  await page.getByLabel("Pairing code").fill("ABCD");
  await checkLook(page, colorScheme === "dark");
}

const VISITS = [
  { name: "all five screens", signedIn: true, visit: visitAllScreens },
  { name: "sign-in", signedIn: false, visit: visitSignIn },
];
const PAGES = WIDTHS.flatMap((width) => SCHEMES.map((colorScheme) => ({ width, colorScheme })));

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const { width, colorScheme } of PAGES) {
      for (const { name, signedIn, visit } of VISITS) {
        const setting = { look, width, colorScheme, signedIn };

        test(`${name}, ${width} px, ${colorScheme}`, async () => {
          assert.deepEqual(await onPhone(browser, setting, (page) => visit(page, setting)), []);
        });
      }
    }

    for (const width of WIDTHS) {
      test(`text at double size, ${width} px`, async () => {
        const setting = { look, width, colorScheme: "light", signedIn: true } as const;
        assert.deepEqual(await onPhone(browser, setting, visitLargeText), []);
      });
    }
  });
}
