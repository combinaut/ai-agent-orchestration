import type { ChatItem } from "#app/types/ChatItem.ts";
import { LOOKS, onPhone, settled, type Setting } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const PAGE = ".kit-push-open .k-page";
const VIEWS = [
  { width: 320, height: 568, size: "310%" },
  { width: 375, height: 667, size: "310%" },
  { width: 667, height: 375, size: "310%" },
  { width: 844, height: 390, size: "310%" },
  { width: 393, height: 852, size: "310%" },
  { width: 375, height: 667, size: "200%" },
  { width: 844, height: 390, size: "200%" },
];
const SHORT = "Testing";
const LONG =
  "Checking each layout of the page with very large text, upright and sideways, before the next picture is taken and compared…";

const said = (id: string, text = id): ChatItem => ({ id, kind: "Agent", text, call: null });
const THREE = ["one", "two", "three"].map((id) => said(id));
const LASTS: Record<string, ChatItem[]> = {
  typed: [{ ...said("last", "Yes"), kind: "Owner" }],
  blocks: [
    said(
      "last",
      "> Quoted words\n> > and inner ones\n\n---\n\n| Animal | Sound it makes at night |\n|---|---|\n| Snake | Hiss |\n\nAll done",
    ),
  ],
  streamed: [said("last", "The tests"), said("last", "The tests pass in both engines now")],
};

const nextFrames = (page: Page) =>
  page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
  );

interface Line {
  text: string;
  /** The element around the words, by its number in the document. */
  owner: number;
  top: number;
  bottom: number;
  left: number;
  right: number;
}

/** Line boxes of one face touch by a few pixels. */
const NEAR_PX = 4;

/** Each line of text that shows in the pushed page and in the tabs. The page clips its own. */
const linesOn = (page: Page): Promise<Line[]> =>
  page.locator(PAGE).evaluate((box) => {
    const view = box.getBoundingClientRect();
    const owners = [...document.querySelectorAll(".kit-push-open *, .kit-tabs *")];

    return owners.flatMap((element, owner) => {
      const [from, to] = box.contains(element) ? [view.top, view.bottom] : [0, innerHeight];
      const isCut = getComputedStyle(element).overflowX === "hidden";
      const end = element.getBoundingClientRect().right;
      const words = element.closest(".sr-only") ? [] : [...element.childNodes];

      return words
        .filter((node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim())
        .flatMap((node) => {
          const range = document.createRange();
          range.selectNodeContents(node);
          const text = node.textContent?.trim() ?? "";

          return [...range.getClientRects()]
            .filter(({ width }) => width > 1)
            .map((rect) => {
              const { left } = rect;
              const right = isCut ? Math.min(rect.right, end) : rect.right;
              const top = Math.max(rect.top, from);
              const bottom = Math.min(rect.bottom, to);

              return { text, owner, top, bottom, left, right };
            });
        });
    });
  });

function crossing(one: Line, two: Line) {
  const high = Math.min(one.bottom, two.bottom) - Math.max(one.top, two.top);
  const wide = Math.min(one.right, two.right) - Math.max(one.left, two.left);

  return one.owner !== two.owner && high > NEAR_PX && wide > 1
    ? [`"${one.text}" crosses "${two.text}" by ${Math.round(high)} px`]
    : [];
}

/** Brings each line to the middle by a scroll of the page, and of the box of a table, then looks for it on the screen. */
const hiddenOn = (page: Page) =>
  page.locator(PAGE).evaluate((box) => {
    const words = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
    const range = document.createRange();
    const hidden: string[] = [];
    const place = box.scrollTop;
    function shows(element: Element, at: number) {
      const side = element.closest(".chat-table") ?? element;
      const middle = box.getBoundingClientRect().top + box.clientHeight / 2;
      const { top = 0, left = 0, height = 0 } = range.getClientRects()[at] ?? {};
      box.scrollTop += top + height / 2 - middle;
      side.scrollLeft += left - side.getBoundingClientRect().left;
      const line = range.getClientRects()[at] ?? new DOMRect();
      const spots = [line.left + 2, line.right - 2].flatMap((x) =>
        [line.top + 4, line.bottom - 4].map((y) => document.elementFromPoint(x, y)),
      );

      return line.width <= 1 || spots.every((spot) => spot && element.contains(spot));
    }

    while (words.nextNode()) {
      const element = words.currentNode.parentElement;
      range.selectNodeContents(words.currentNode);
      const lines = element?.closest(".sr-only") ? [] : [...range.getClientRects()];
      const isHidden = element && lines.some((_, at) => !shows(element, at));
      hidden.push(...(isHidden ? [`"${words.currentNode.textContent}" stays hidden`] : []));
    }

    box.scrollTop = place;

    return hidden;
  });

async function faultsOf(page: Page) {
  const lines = await linesOn(page);
  const left = await page
    .locator(PAGE)
    .evaluate((box) => box.scrollHeight - box.clientHeight - box.scrollTop);

  return [
    ...(left > 1 ? [`${left} px are left to the end`] : []),
    ...lines.flatMap((one, at) => lines.slice(at + 1).flatMap((two) => crossing(one, two))),
    ...(await hiddenOn(page)),
  ];
}

async function openEmpty(page: Page, mac: Mac) {
  mac.chat.page = { ...mac.chat.page, generation: "last", items: [], before: null, status: SHORT };
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.locator(".chat-now").waitFor({ state: "attached" });
  await settled(page);
}

/** Loses the Mac for good: first the spinner with the time, then the Reload notice with it. */
async function loseMac(page: Page, mac: Mac, look: (state: string) => Promise<void>) {
  await page.route("**/api/stream", (route) => route.fulfill({ status: 503 }));
  mac.chat.drop();
  await page.locator(".chat-wait").waitFor({ state: "attached" });
  await page
    .locator(".kit-push-open .kit-bar-word:visible", { hasText: "Offline, as of" })
    .waitFor();
  await look("offline with the spinner");

  const notice = page.locator(".chat > .kit-banner");

  /* oxlint-disable no-await-in-loop */
  for (let tries = 0; tries < 50 && (await notice.count()) === 0; tries += 1) {
    await page.clock.fastForward(6_100);
    await page.waitForTimeout(50);
  }
  /* oxlint-enable no-await-in-loop */

  await notice.waitFor({ state: "attached" });
  await look("offline with the Reload notice");
}

const showsEveryWord = (size: string, last: ChatItem[]) => async (page: Page, mac: Mac) => {
  const faults: string[] = [];

  async function look(state: string) {
    await settled(page);
    await nextFrames(page);
    faults.push(...(await faultsOf(page)).map((fault) => `${state}: ${fault}`));
  }

  await page.clock.install();
  await page.evaluate((fontSize) => {
    document.documentElement.style.fontSize = fontSize;
  }, size);
  await openEmpty(page, mac);

  for (const [name, status] of Object.entries({ long: LONG, short: SHORT })) {
    for (const item of last) {
      /* oxlint-disable no-await-in-loop */
      mac.chat.send({ items: [...THREE, item], status });
      const end = item.text.split("\n").at(-1) ?? "";
      const whole = new RegExp(`^(?:You:)?\\s*${end}\\s*$`);
      await page.locator("[data-item=last]").getByText(whole).waitFor();
      await page.locator(".chat-now-text", { hasText: status }).waitFor({ state: "attached" });
      await look(`${name} status`);
      /* oxlint-enable no-await-in-loop */
    }
  }

  await loseMac(page, mac, look);
  assert.deepEqual(faults, []);
};

const REST_MS = 200;

/** Presses a key and returns the place where the page comes to rest. */
async function placeAfter(page: Page, key: string) {
  await page.keyboard.press(key);

  return page.locator(PAGE).evaluate(async (box, rest) => {
    const pause = () => new Promise((done) => setTimeout(done, rest));
    let place = NaN;

    /* oxlint-disable no-await-in-loop */
    while (place !== box.scrollTop) {
      place = box.scrollTop;
      await pause();
    }
    /* oxlint-enable no-await-in-loop */

    return { top: place, left: box.scrollHeight - box.clientHeight - place };
  }, REST_MS);
}

const ringOf = (page: Page) =>
  page.locator(PAGE).evaluate((box) => getComputedStyle(box).outlineStyle);

const scrollsByKey = (size: string) => async (page: Page, mac: Mac) => {
  await page.evaluate((fontSize) => {
    document.documentElement.style.fontSize = fontSize;
  }, size);
  await openEmpty(page, mac);
  const items = Array.from({ length: 40 }, (_, at) => said(`n${at}`, `number ${at}`));
  mac.chat.send({ items, status: SHORT });
  await page.locator("[data-item=n39]").waitFor({ state: "attached" });
  await settled(page);

  const heading = page.locator(".kit-push-open h2");
  assert.equal(await heading.evaluate((one) => one === document.activeElement), true);
  const box = page.getByRole("group", { name: await heading.innerText(), exact: true });
  const hasFocus = () => box.evaluateAll(([one]) => one === document.activeElement);

  /* oxlint-disable no-await-in-loop */
  for (let tabs = 0; tabs < 4 && !(await hasFocus()); tabs += 1) {
    await page.keyboard.press("Tab");
  }
  /* oxlint-enable no-await-in-loop */

  assert.equal(await hasFocus(), true, "Tab does not reach the page");
  assert.equal(await ringOf(page), "solid");
  assert.ok((await placeAfter(page, "Home")).top <= 1, "Home does not reach the start");
  assert.ok((await placeAfter(page, "End")).left <= 1, "End does not reach the end");
  assert.ok((await placeAfter(page, "ArrowUp")).left > 1, "ArrowUp does not scroll");
};

async function tapsWithoutARing(page: Page) {
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await settled(page);
  await page.locator(".chat-mine").last().tap();
  assert.equal(await ringOf(page), "none");
}

for (const look of ["ios", "android"] as const) {
  describe(look, { concurrency: 3 }, () => {
    let browser: Browser;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const { size, ...view } of VIEWS) {
      const setting: Setting = { look, ...view, colorScheme: "light", signedIn: true };

      for (const [kind, last] of Object.entries(LASTS)) {
        test(`no words cross or hide at ${view.width}x${view.height}, ${size}, last ${kind}`, async () => {
          const faults = await onPhone(browser, setting, showsEveryWord(size, last));
          assert.deepEqual(
            faults.filter((fault) => !fault.includes("status of 503")),
            [],
          );
        });
      }
    }
  });
}

for (const look of ["ios", "android"] as const) {
  describe(`${look} by key`, () => {
    let browser: Browser;
    const phone = { look, width: 375, height: 667, colorScheme: "light", signedIn: true } as const;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const size of ["100%", "200%", "310%"]) {
      test(`Tab reaches the page and the keys scroll it, ${size}`, async () => {
        assert.deepEqual(await onPhone(browser, phone, scrollsByKey(size)), []);
      });
    }

    test("a tap on the page shows no focus ring", async () => {
      assert.deepEqual(await onPhone(browser, phone, tapsWithoutARing), []);
    });
  });
}
