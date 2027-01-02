import { LOOKS, onPhone } from "#browser/phone.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const REST = "The rest of this text is on your Mac.";

/** The app gives up its first stream after 8 s. */
async function rowsOfFirstTry(page: Page) {
  const rows = page.locator(".k-list .kit-row");
  await rows.nth(62).waitFor({ timeout: 8_000 });

  return rows;
}

async function loadOnce(page: Page) {
  await rowsOfFirstTry(page);
  await page.getByRole("button", { name: "Agents" }).first().click();
  await page.getByText("Other agents").waitFor();
  assert.equal(await page.getByText("Reconnecting").count(), 0);
}

async function readMarked(page: Page) {
  const sheet = page.locator("[role=dialog]:not([inert])");
  const rows = await rowsOfFirstTry(page);
  assert.equal(await page.getByText(REST).count(), 0);
  await rows.first().locator("button").click();
  await sheet.getByRole("button", { name: /First free day/ }).waitFor();
  assert.equal(await sheet.getByText(REST).count(), 0);
  await sheet.getByRole("button", { name: "Close" }).click();
  await rows.nth(62).locator("button").click();
  await sheet.getByText(REST, { exact: true }).waitFor();
}

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    const weak = {
      look,
      width: 390,
      colorScheme: "light",
      signedIn: true,
      mode: "weak",
    } as const;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    test("64 long texts load on the first try on a weak line", async () => {
      assert.deepEqual(await onPhone(browser, weak, loadOnce), []);
    });

    test("an opened entry says when the rest of its text is on the Mac", async () => {
      assert.deepEqual(await onPhone(browser, weak, readMarked), []);
    });
  });
}
