import type { ChatItem } from "#app/types/ChatItem.ts";
import { LOOKS, onPhone, settled } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const owner = (id: string, text: string): ChatItem => ({ id, kind: "Owner", text, call: null });
const photo = (id: string): ChatItem => ({ ...owner(id, "Picture"), attachment: "Picture" });
const items: ChatItem[] = [
  photo("1-0"),
  owner("2-0", "Here are the three covers."),
  photo("2-1"),
  photo("2-2"),
  photo("2-3"),
  owner("2-4", "Use the middle one."),
  { ...owner("3-0", "Coast guide.pdf"), attachment: "File" },
  owner("4-0", "Picture"),
  { ...photo("5-0"), kind: "Output", call: "a" },
];

async function showMedia(page: Page, mac: Mac) {
  mac.chat.page = { ...mac.chat.page, generation: "media", items, before: null, status: "Testing" };
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.locator(".chat-fold").waitFor();
  await settled(page);
  const bubbles = page.locator(".chat-mine");
  assert.equal(await bubbles.count(), 4);
  assert.doesNotMatch(await bubbles.first().innerText(), /Picture/);
  await checkFileWrap(page);
  assert.equal(await bubbles.first().getByRole("img", { name: "Picture", exact: true }).count(), 1);
  await checkOrder(page);
  assert.equal(await bubbles.nth(2).locator("svg").count(), 1);
  assert.match(await bubbles.nth(2).innerText(), /Coast guide\.pdf/);
  assert.match(await bubbles.last().innerText(), /Picture/);
  assert.equal(await bubbles.last().locator("svg").count(), 0);
  assert.ok(
    await bubbles.evaluateAll((nodes) =>
      nodes.every((node) => node.scrollWidth <= node.clientWidth + 1),
    ),
  );
  await page.locator(".chat-fold").tap();
  assert.equal(await page.locator(".chat-output").getByRole("img", { name: "Picture" }).count(), 1);
}

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());
    for (const [width, height, size] of [
      [393, 852, ""],
      [393, 852, "310%"],
      [1024, 768, ""],
    ] as const) {
      test(`attachments at ${width} ${size}`, async () => {
        const setting = { look, width, height, signedIn: true, colorScheme: "light" as const };
        assert.deepEqual(
          await onPhone(browser, setting, async (page, mac) => {
            await page.evaluate((font) => {
              document.documentElement.style.fontSize = font;
            }, size);
            await showMedia(page, mac);
          }),
          [],
        );
      });
    }
  });
}

async function checkOrder(page: Page) {
  const mixed = page.locator(".chat-mine").nth(1);
  const photos = mixed.getByRole("img", { name: "3 pictures" });
  assert.equal(await photos.locator("svg").count(), 3);
  assert.deepEqual(
    await mixed.evaluate((node) =>
      Array.from(node.children)
        .slice(1)
        .map((child) => child.getAttribute("aria-label") ?? child.textContent),
    ),
    ["Here are the three covers.", "3 pictures", "Use the middle one."],
  );
  if (await page.evaluate(() => document.documentElement.style.fontSize === "")) {
    const tops = await photos
      .locator("svg")
      .evaluateAll((nodes) => nodes.map((node) => node.getBoundingClientRect().top));
    assert.equal(new Set(tops).size, 1);
  }
}

async function checkFileWrap(page: Page) {
  if (await page.evaluate(() => document.documentElement.style.fontSize === "310%")) {
    const file = page.locator(".chat-mine").nth(2).locator(".chat-attachment");
    assert.ok(
      await file.evaluate(
        (node) =>
          (node.lastElementChild?.getBoundingClientRect().top ?? -1) >=
          (node.firstElementChild?.getBoundingClientRect().bottom ?? 0),
      ),
    );
  }
}
