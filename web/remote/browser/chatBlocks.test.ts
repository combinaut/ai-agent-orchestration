import type { ChatItem } from "#app/types/ChatItem.ts";
import { cutOff } from "#browser/looks.ts";
import { LOOKS, onPhone, settled, type Setting, topOf } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";

const PAGE = ".kit-push-open .k-page";
const SIZES = [
  { width: 393, height: 852 },
  { width: 844, height: 390 },
];
const SMALL =
  "| Animal | Legs | Sound |\n|:--|--:|:-:|\n| Snake | 0 | Hiss |\n| Duck | 2 | Quack |";
const WIDE = [
  "| Check | Engine | Result | What it looks at | Address | How it is measured |",
  "|---|---|---|---|---|---|",
  "| **Tables** | WebKit | `green` | Each word of a long sentence stays whole while the box scrolls | https://a.example/one | By the boxes around its words, in both engines, upright and sideways |",
  "| Quotes | Chromium | x \\| y | Short | [two](https://a.example/two) |",
].join("\n");
const QUOTE = "> Outer words\n> - entry\n>\n> > Inner words\n>\n> ```\n> code\n> ```";

const said = (id: string, text: string): ChatItem => ({ id, kind: "Agent", text, call: null });

async function openWith(page: Page, mac: Mac, items: ChatItem[]) {
  mac.chat.page = {
    ...mac.chat.page,
    generation: "blocks",
    items,
    before: null,
    status: "Testing",
  };
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.locator(`[data-item="${items.at(-1)?.id}"]`).waitFor();
  await settled(page);
}

const fontSizeOf = (part: Locator) => part.evaluate((one) => getComputedStyle(one).fontSize);
const leftOf = async (part: Locator) => (await part.boundingBox())?.x ?? NaN;
const colourOf = (part: Locator) => part.evaluate((one) => getComputedStyle(one).borderLeftColor);

const widthsOf = (box: Locator) =>
  box.evaluate(({ scrollWidth, clientWidth }) => ({ scrollWidth, clientWidth }));

/** Each word of a cell that stands on more than one line. */
const brokenIn = (table: Locator) =>
  table.evaluate((box) => {
    const texts = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
    const range = document.createRange();
    const broken: string[] = [];

    while (texts.nextNode()) {
      const text = texts.currentNode.textContent ?? "";

      for (const { 0: word, index } of text.matchAll(/[a-z]+/gi)) {
        range.setStart(texts.currentNode, index);
        range.setEnd(texts.currentNode, index + word.length);
        broken.push(...(range.getClientRects().length > 1 ? [word] : []));
      }
    }

    return broken;
  });

async function showsTables(page: Page, mac: Mac) {
  await openWith(page, mac, [said("small", SMALL), said("wide", WIDE)]);
  const [small, wide] = [
    page.locator("[data-item=small] table"),
    page.locator(".chat-table").last(),
  ];
  const sides = await small
    .locator("tr")
    .last()
    .locator("td")
    .evaluateAll((cells) => cells.map((cell) => getComputedStyle(cell).textAlign));
  assert.deepEqual(sides, ["left", "right", "center"]);
  assert.equal(await small.locator("th[scope=col]").count(), 3);
  assert.equal(
    await fontSizeOf(small.locator("td").first()),
    await fontSizeOf(page.locator(".chat")),
  );
  const fit = await widthsOf(page.locator(".chat-table").first());
  assert.equal(fit.scrollWidth, fit.clientWidth);

  assert.deepEqual(await brokenIn(wide), []);
  assert.equal(await wide.getByText("x | y").count(), 1);
  assert.deepEqual(
    await wide.locator("a").evaluateAll((links) => links.map((link) => link.getAttribute("href"))),
    ["https://a.example/one", "https://a.example/two"],
  );
  const whole = await widthsOf(page.locator(PAGE));
  assert.equal(whole.scrollWidth, whole.clientWidth);
}

/** A finger on this part goes to the right. Returns how far the page follows. */
const swipeOn = (part: Locator) =>
  part.evaluate((target) => {
    const push = target.closest(".kit-push") ?? document.body;
    const page = push.querySelector(".k-page") ?? push;
    const start = page.getBoundingClientRect().left;
    const { left, top } = target.getBoundingClientRect();
    Element.prototype.setPointerCapture = () => undefined;
    const send = (type: string, x: number) =>
      target.dispatchEvent(
        new PointerEvent(type, {
          bubbles: true,
          isPrimary: true,
          pointerId: 7,
          clientX: left + 5 + x,
          clientY: top + 5,
        }),
      );
    send("pointerdown", 0);
    [12, 40, 80].forEach((x) => send("pointermove", x));
    const way = page.getBoundingClientRect().left - start;
    send("pointercancel", 80);

    return way;
  });

async function scrollsTheTable(page: Page, mac: Mac) {
  const items = [said("wide", WIDE), said("words", "Words")];
  await openWith(page, mac, items);
  const box = page.getByRole("group", { name: "Table", exact: true });
  const hasFocus = () => box.evaluate((one) => one === document.activeElement);

  /* oxlint-disable no-await-in-loop */
  for (let tabs = 0; tabs < 5 && !(await hasFocus()); tabs += 1) {
    await page.keyboard.press("Tab");
  }
  /* oxlint-enable no-await-in-loop */

  assert.equal(await hasFocus(), true, "Tab does not reach the table");
  await page.keyboard.press("ArrowRight", { delay: 300 });
  assert.ok((await box.evaluate((one) => one.scrollLeft)) > 0, "the key does not scroll it");
  assert.equal(await page.evaluate(() => scrollX), 0);
  assert.equal(await swipeOn(box.locator("th").first()), 0);
  assert.ok(
    (await swipeOn(page.getByText("Words", { exact: true }))) > 0,
    "no swipe starts beside the table",
  );
}

async function showsQuotes(page: Page, mac: Mac) {
  await openWith(page, mac, [
    { ...said("asked", "Which one?"), kind: "Question" },
    said("plain", "Words"),
    said("quote", QUOTE),
  ]);
  const [outer, inner] = [page.locator("blockquote").first(), page.locator("blockquote").last()];
  const start = await leftOf(page.getByText("Words", { exact: true }));
  assert.ok((await leftOf(page.getByText("Outer words"))) - start >= 10);
  assert.ok((await leftOf(page.getByText("Inner words"))) - (await leftOf(inner)) >= 10);
  assert.ok((await leftOf(inner)) > (await leftOf(outer)));
  assert.notEqual(await colourOf(outer), await colourOf(page.locator(".chat-question")));
  assert.deepEqual([await outer.locator("li").count(), await outer.locator("pre").count()], [1, 1]);
}

async function showsLines(page: Page, mac: Mac) {
  await openWith(page, mac, [said("line", "Above\n---\nBelow")]);
  const [line, above, below] = [
    await page.locator(".chat hr").boundingBox(),
    await page.getByText("Above").boundingBox(),
    await page.getByText("Below").boundingBox(),
  ];
  assert.ok(line && above && below);
  assert.ok(line.height <= 2 && Math.abs(line.width - above.width) < 1);
  assert.ok(line.y >= above.y + above.height && below.y >= line.y + line.height);
  const weight = (words: string) =>
    page.getByText(words).evaluate((one) => getComputedStyle(one).fontWeight);
  assert.equal(await weight("Above"), await weight("Below"));
}

const HEAD = `| ${Array.from({ length: 16 }, (_, at) => `Column number ${at}`).join(" | ")} |`;
const HALVES = [
  HEAD,
  `${HEAD}\n|`,
  `${HEAD}\n|${"---|".repeat(16)}`,
  `${HEAD}\n|${"---|".repeat(16)}\n| one`,
  `${HEAD}\n|${"---|".repeat(16)}\n| one |\n\n>`,
  `${HEAD}\n|${"---|".repeat(16)}\n| one |\n\n> two\n\n-`,
  `${HEAD}\n|${"---|".repeat(16)}\n| one |\n\n> two\n\n---\n${"end ".repeat(200)}`,
];

/** The reader is just above the end, and the text there gets shorter as it turns into a table. */
async function keepsThePlace(page: Page, mac: Mac) {
  const first = `${"Many words before. ".repeat(150)}\n\nHeld words\n\n`;
  await openWith(page, mac, [said("log", first + HALVES[0])]);
  await page.locator(PAGE).evaluate(async (box) => {
    box.scrollBy(0, -60);
    await new Promise((done) => setTimeout(done, 100));
  });
  const jump = page.getByRole("button", { name: "Jump to now" });
  await jump.waitFor();
  const held = page.getByText("Held words");
  const top = await topOf(held);

  for (const half of HALVES) {
    /* oxlint-disable no-await-in-loop */
    mac.chat.send({ items: [said("log", first + half)] });
    await page.waitForTimeout(150);
    assert.equal(await jump.count(), 1, `follows at ${half.slice(HEAD.length, -1).slice(0, 80)}`);
    /* oxlint-enable no-await-in-loop */
  }

  const moved = (await topOf(held)) - top;
  assert.ok(Math.abs(moved) <= 1.5, `moved by ${moved}`);
}

async function cutsNothing(page: Page, mac: Mac) {
  await openWith(page, mac, [said("all", `${SMALL}\n\n${QUOTE}\n\n---\n\nEnd`)]);
  assert.deepEqual(await cutOff(page), []);
}

const CHECKS: { name: string; visit: (page: Page, mac: Mac) => Promise<void> }[] = [
  { name: "a table keeps its sides and its words", visit: showsTables },
  { name: "a wide table scrolls by itself", visit: scrollsTheTable },
  { name: "a quote has a quiet bar and holds other parts", visit: showsQuotes },
  { name: "a line crosses the text", visit: showsLines },
  { name: "a reader keeps the place while a table arrives", visit: keepsThePlace },
  { name: "nothing is cut off", visit: cutsNothing },
];

for (const look of ["ios", "android"] as const) {
  describe(look, { concurrency: 3 }, () => {
    let browser: Browser;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const size of SIZES) {
      const setting: Setting = { look, ...size, colorScheme: "light", signedIn: true };

      for (const { name, visit } of CHECKS) {
        test(`${name} at ${size.width}x${size.height}`, async () => {
          assert.deepEqual(await onPhone(browser, setting, visit), []);
        });
      }
    }
  });
}
