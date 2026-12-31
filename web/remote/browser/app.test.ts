import { brightness, cutOff, hiddenTabs } from "#browser/looks.ts";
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

async function visitTodo(page: Page, { width, colorScheme }: Setting) {
  const dark = colorScheme === "dark";
  await page.getByText("Merges to approve").waitFor();
  assert.equal(await page.locator("nav button").count(), 5);
  assert.deepEqual(await hiddenTabs(page), []);
  await checkLook(page, dark);

  await page.getByRole("button", { name: /date picker/ }).click();

  if (width < 700) {
    const sheet = page.getByRole("dialog");
    await sheet.getByText("First free day", { exact: true }).click();
    await checkLook(page, dark);
    await page.keyboard.press("Escape");
    await page.locator("[role=dialog][inert]").waitFor({ state: "attached" });
  } else {
    await page.locator("section").getByText("First free day", { exact: true }).waitFor();
  }

  await page.getByRole("button", { name: "Safety", exact: true }).click();
  await page.getByRole("button", { name: "Sign out" }).waitFor();
  await checkLook(page, dark);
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
  await page.getByRole("button", { name: "Pair this device" }).click();
  await page.getByLabel("Pairing code").fill("ABCD");
  await checkLook(page, colorScheme === "dark");
}

const VISITS = [
  { name: "To do", signedIn: true, visit: visitTodo },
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
