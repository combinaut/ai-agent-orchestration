import type { ChatItem } from "#app/types/ChatItem.ts";
import { LOOKS, onPhone, settled, type Setting } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const PAGE = ".kit-push-open .k-page";
const LARGE = "310%";
const VIEWS = [
  { width: 375, height: 667, size: LARGE },
  { width: 667, height: 375, size: LARGE },
  { width: 844, height: 390, size: LARGE },
  { width: 393, height: 852, size: "" },
];
const STATUSES = {
  short: "Testing",
  long: "Checking each layout of the page with very large text, upright and sideways, before the next picture is taken and compared…",
};

const said = (id: string, text = id): ChatItem => ({ id, kind: "Agent", text, call: null });
const THREE = ["one", "two", "three"].map((id) => said(id));
const LAST_ITEMS: ChatItem[] = [
  said("four"),
  { ...said("bubble"), kind: "Owner" },
  { ...said("question"), kind: "Question" },
  { ...said("steps", "ls"), kind: "Command" },
  said("code", "```\none\ntwo\n```"),
  said("list", "- one\n- two"),
];

const nextFrames = (page: Page) =>
  page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
  );

/** The part of the page that no fade touches. */
const clearPart = (page: Page) =>
  page.locator(PAGE).evaluate((box) => {
    const { top, bottom } = box.getBoundingClientRect();
    const fade = getComputedStyle(box).maskImage.matchAll(/(-?[\d.]+)px/g);
    const [, from = NaN, end = NaN] = [...fade].map(([, px]) => Number(px));

    return { top: top + from, bottom: bottom - Math.abs(end), third: box.clientHeight / 3 };
  });

/** The last line of text of the last item. */
const lastLine = (page: Page) =>
  page
    .locator(`${PAGE} [data-item]`)
    .last()
    .evaluate((item) => {
      const words = document.createTreeWalker(item, NodeFilter.SHOW_TEXT);
      const lines: DOMRect[] = [];

      while (words.nextNode()) {
        const range = document.createRange();
        range.selectNodeContents(words.currentNode);
        lines.push(...range.getClientRects());
      }

      return lines.findLast(({ width }) => width > 1)?.toJSON() as DOMRect;
    });

const nowBox = (page: Page) =>
  page.locator(".chat-now").evaluate((part) => part.getBoundingClientRect().toJSON() as DOMRect);

async function assertClear(page: Page, about: string) {
  await nextFrames(page);
  const [clear, line, now] = [await clearPart(page), await lastLine(page), await nowBox(page)];
  const told = `${about}: ${JSON.stringify({ clear, line, now })}`;
  assert.ok(line.top >= clear.top - 0.5, `the line is in the fade, ${told}`);
  assert.ok(line.bottom <= now.top + 0.5, `the line is under the status, ${told}`);
  assert.ok(now.bottom <= clear.bottom + 0.5, `the status is in the fade, ${told}`);
  assert.ok(now.height <= clear.third + 0.5, `the status is high, ${told}`);
}

/** Every word of the status comes into its box. */
async function assertReads(page: Page, status: string) {
  const text = page.locator(".chat-now-text");
  assert.equal(await text.textContent(), status);
  const now = await nowBox(page);
  const first = await text.boundingBox();
  await page.locator(".chat-now").evaluate((box) => box.scrollTo(0, box.scrollHeight));
  const last = await text.boundingBox();
  await page.locator(".chat-now").evaluate((box) => box.scrollTo(0, 0));
  assert.ok(first && first.y >= now.top - 1, "the first line is cut");
  assert.ok(last && last.y + last.height <= now.bottom + 1, "the last line is cut");
}

async function openEmpty(page: Page, mac: Mac, status: string) {
  mac.chat.page = { ...mac.chat.page, generation: "last", items: [], before: null, status };
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.locator(".chat-now").waitFor();
  await settled(page);
}

const showsLastLine = (size: string, status: string) => async (page: Page, mac: Mac) => {
  await page.evaluate((fontSize) => {
    document.documentElement.style.fontSize = fontSize;
  }, size);
  await openEmpty(page, mac, status);

  for (const items of [THREE, ...LAST_ITEMS.map((last) => THREE.concat(last))]) {
    /* oxlint-disable no-await-in-loop */
    const id = items.at(-1)?.id ?? "";
    mac.chat.send({ items });
    await page.locator(`${PAGE} [data-item="${id}"]`).waitFor();
    await page.locator(".chat-now-text").waitFor();
    await assertClear(page, id);
    await assertReads(page, status);
    /* oxlint-enable no-await-in-loop */
  }

  mac.chat.drop();
  await page.locator(".chat-wait").waitFor();
  await assertClear(page, "the spinner");
};

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const { size, ...view } of VIEWS) {
      const setting: Setting = { look, ...view, colorScheme: "light", signedIn: true };
      const place = `${view.width}x${view.height} at ${size || "100%"}`;

      for (const [length, status] of Object.entries(STATUSES)) {
        test(`the last line stands clear of a ${length} status, ${place}`, async () => {
          const faults = await onPhone(browser, setting, showsLastLine(size, status));
          assert.deepEqual(faults, []);
        });
      }
    }
  });
}
