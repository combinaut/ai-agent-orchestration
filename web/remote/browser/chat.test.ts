import type { ChatItem } from "#app/types/ChatItem.ts";
import { cutOff } from "#browser/looks.ts";
import { leaveAndReturn, LOOKS, onPhone, settled, type Setting, topOf } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const PAGE = ".kit-push-open .k-page";
const UPRIGHT = { width: 390, height: 844 };
const SIDEWAYS = { width: 844, height: 390 };
const WIDE_CODE = `const all = ${"wide ".repeat(60)}`;

const said = (id: string, text = `${id} `.repeat(40)): ChatItem => ({
  id,
  kind: "Agent",
  text,
  call: null,
});

async function openChat(page: Page) {
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.getByText("Checking the landscape layout…").waitFor();
  await settled(page);
}

/** How far the page is from its end. */
const fromEnd = (page: Page) =>
  page
    .locator(PAGE)
    .evaluate((box) => Math.round(box.scrollHeight - box.clientHeight - box.scrollTop));

/** A person scrolls; the page hears of it before this ends. */
async function scrollBy(page: Page, way: number) {
  await page.locator(PAGE).evaluate(async (box, px) => {
    const { promise, resolve } = Promise.withResolvers<void>();
    box.addEventListener("scroll", () => resolve(), { once: true });
    box.scrollBy(0, px);
    await promise;
  }, way);
}

const jump = (page: Page) => page.getByRole("button", { name: "Jump to now" });
const wordsOf = (page: Page, text: string) => page.getByText(text).first();
const HELD = "That reproduces it.";

async function add(page: Page, mac: Mac, id: string) {
  mac.chat.send({ items: [...mac.chat.page.items, said(id)] });
  await wordsOf(page, `${id} ${id}`).waitFor({ state: "attached" });
}

async function assertStays(page: Page, text: string, change: () => Promise<void>) {
  const top = await topOf(wordsOf(page, text));
  await change();
  await page.waitForTimeout(100);
  const moved = (await topOf(wordsOf(page, text))) - top;
  assert.ok(Math.abs(moved) <= 1.5, `moved by ${moved}`);
}

/** The scroll event comes with the next frame. */
const nextFrames = (page: Page) =>
  page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
  );

async function readUp(page: Page) {
  await scrollBy(page, -500);
  await wordsOf(page, HELD).evaluate((part) => part.scrollIntoView({ block: "center" }));
  await jump(page).waitFor();
  await nextFrames(page);
}

async function follows(page: Page, mac: Mac) {
  assert.ok((await fromEnd(page)) <= 1);
  assert.equal(await jump(page).count(), 0);
  await add(page, mac, "new");
  await page.waitForTimeout(100);
  assert.ok((await fromEnd(page)) <= 1);
}

async function holds(page: Page, mac: Mac) {
  await readUp(page);
  await assertStays(page, HELD, () => add(page, mac, "new"));
  await jump(page).tap();
  await jump(page).waitFor({ state: "detached" });
  assert.ok((await fromEnd(page)) <= 1);
  await add(page, mac, "newer");
  await page.waitForTimeout(100);
  assert.ok((await fromEnd(page)) <= 1);
}

async function holdsForFolds(page: Page) {
  const last = page.locator(".chat-fold").last();
  const top = await topOf(last);
  await last.tap();
  await page.locator(".chat-command").waitFor();
  assert.ok(Math.abs((await topOf(last)) - top) <= 1.5, "opening moved the line");

  await readUp(page);
  const fold = page.locator(".chat-fold").nth(1);
  await fold.evaluate((part) => part.scrollIntoView({ block: "center" }));
  const place = await topOf(fold);
  await fold.tap();
  await page.getByText("FAIL  keeps the first visible line").waitFor();
  assert.ok(Math.abs((await topOf(fold)) - place) <= 1.5);
  await fold.tap();
  await page.waitForTimeout(100);
  assert.ok(Math.abs((await topOf(fold)) - place) <= 1.5);
}

const event = (id: string): ChatItem => ({
  ...said(id, `Title of ${id} ${"long ".repeat(30)}\n${`${id} says\n`.repeat(30)}`),
  kind: "Event",
});

/** New events join the open run below the reader. */
async function holdsForEvents(page: Page, mac: Mac) {
  const { items } = mac.chat.page;
  mac.chat.send({ items: [...items, event("e1")] });
  const fold = page.locator(".chat-fold").last();
  await fold.getByText("Title of e1").waitFor();
  const closed = await fold.boundingBox();
  assert.ok(closed && closed.height < 50, "a closed event is one line");

  await page.touchscreen.tap(closed.x + 20, closed.y + closed.height / 2);
  const body = page.locator(".chat-event-body").first();
  await body.waitFor();
  assert.ok(Math.abs((await topOf(fold)) - closed.y) <= 1.5, "opening moved the line");

  await scrollBy(page, 200);
  await nextFrames(page);
  const top = await topOf(body);
  mac.chat.send({ items: [...items, event("e1"), event("e2")] });
  await page.getByText("2 messages").waitFor({ state: "attached" });
  await page.waitForTimeout(100);
  assert.equal(await page.locator(".chat-event").count(), 2);
  assert.ok(Math.abs((await topOf(body)) - top) <= 1.5, "a new event moved the words");
}

const firstWords = (page: Page) =>
  page.locator(PAGE).evaluate((box) => {
    const line =
      box.getBoundingClientRect().top + parseFloat(getComputedStyle(box).scrollPaddingTop);
    return [...box.querySelectorAll("[data-item]")].find(
      (part) => part.getBoundingClientRect().bottom > line + 1,
    )?.textContent;
  });

async function holdsForTurns(page: Page) {
  await page.setViewportSize(SIDEWAYS);
  await page.waitForTimeout(200);
  assert.ok((await fromEnd(page)) <= 1, "a turn leaves the end");
  await page.setViewportSize(UPRIGHT);
  await page.waitForTimeout(200);
  assert.ok((await fromEnd(page)) <= 1, "a turn back leaves the end");

  await readUp(page);
  const first = await firstWords(page);
  await page.setViewportSize(SIDEWAYS);
  await page.waitForTimeout(200);
  assert.equal(await firstWords(page), first);
  await page.setViewportSize(UPRIGHT);
  await page.waitForTimeout(200);
  assert.equal(await firstWords(page), first);
}

async function keepsPlaceOverTabs(page: Page) {
  await readUp(page);
  await assertStays(page, HELD, async () => {
    await page.getByRole("button", { name: "PRs", exact: true }).tap();
    await page.getByRole("button", { name: "Agents", exact: true }).tap();
    await wordsOf(page, HELD).waitFor();
    await settled(page);
  });
}

async function scrollsCodeOnly(page: Page, mac: Mac) {
  const long = "w".repeat(900);
  mac.chat.send({
    items: [
      said("long", `${long} https://example.org/${long}`),
      { ...said("mine", long), kind: "Owner" },
      { ...said("gap", long), kind: "Gap" },
      { ...said("event", `${long}\n${long}`), kind: "Event" },
      { ...said("code", WIDE_CODE), kind: "Command" },
      { ...said("diff", `@@ -1 +1 @@\n-${WIDE_CODE}\n+${WIDE_CODE}`), kind: "Diff" },
    ],
    generation: "wide",
    status: long,
  });
  await page.locator(".chat-fold").last().tap();
  const code = page.locator(".chat-command");
  await code.waitFor();
  const widths = await page.locator(PAGE).evaluate((box) => [box.scrollWidth, box.clientWidth]);
  assert.equal(widths[0], widths[1]);
  assert.equal(
    await code.evaluate((box) => {
      box.scrollBy(80, 0);
      return box.scrollLeft;
    }),
    80,
  );
  assert.equal(await page.evaluate(() => scrollX), 0);
}

async function looksRight(page: Page) {
  const small = await page
    .locator(".kit-push-open :is(.chat-fold, .chat-more, .kit-push-back)")
    .evaluateAll((parts) =>
      parts
        .map((part) => part.getBoundingClientRect())
        .filter(({ width, height }) => width < 44 || height < 44)
        .map(({ width, height }) => `${width} x ${height}`),
    );
  assert.deepEqual(small, []);
  assert.deepEqual(await cutOff(page), []);
  await readUp(page);
  const button = await jump(page).boundingBox();
  const tabs = await page.locator(".kit-tabs-in").boundingBox();
  assert.ok(button && tabs && button.height >= 44 && button.width >= 44);
  assert.ok(button.y + button.height <= tabs.y, "the arrow covers the tabs");
}

async function namesTheAi(page: Page) {
  await page.setViewportSize({ width: 402, height: 874 });
  const line = page.locator(".kit-push-open .kit-bar-sub");
  assert.equal((await line.innerText()).trim(), "Claude · opus-4-6");
  assert.equal(await line.locator("span").evaluate((one) => one.scrollWidth - one.clientWidth), 0);
}

async function staysCalm(page: Page) {
  await page.emulateMedia({ reducedMotion: "reduce" });
  const moving = await page
    .locator(".chat .kit-work i")
    .evaluateAll((bars) => bars.map((bar) => getComputedStyle(bar).animationName));
  assert.deepEqual(moving, ["none", "none", "none"]);
}

async function turnsDark(page: Page) {
  const colors = () =>
    page.locator(".chat-mine, .chat-now-text, .chat-fold").evaluateAll((parts) =>
      parts.map((part) => {
        const { color, backgroundColor } = getComputedStyle(part);
        return [color, part.matches(".chat-mine") ? backgroundColor : ""];
      }),
    );
  const light = await colors();
  await page.emulateMedia({ colorScheme: "dark" });
  const dark = await colors();
  assert.ok(
    dark.every(
      ([ink, ground], at) => ink !== light[at]?.[0] && (!ground || ground !== light[at]?.[1]),
    ),
  );
}

/** Each scroll place survives a slow way back, at a size of text where much has to move. */
async function holdsForReturns(page: Page, mac: Mac) {
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "185%";
  });
  await page.waitForTimeout(100);
  await readUp(page);
  await assertStays(page, HELD, async () => {
    await leaveAndReturn(page, 0);
    await add(page, mac, "new");
  });
  assert.equal(await jump(page).count(), 1);
}

const CHECKS: { name: string; visit: (page: Page, mac: Mac) => Promise<void> }[] = [
  { name: "it opens at the end and follows it", visit: follows },
  { name: "a reader holds the place until Jump to now", visit: holds },
  { name: "the bar names the AI in full", visit: namesTheAi },
  { name: "a run opens and closes under the finger", visit: holdsForFolds },
  { name: "an event opens under the finger and stays", visit: holdsForEvents },
  { name: "a turn keeps the end and the place", visit: holdsForTurns },
  { name: "a return keeps the place", visit: holdsForReturns },
  { name: "another tab keeps the place", visit: keepsPlaceOverTabs },
  { name: "code moves sideways, the page does not", visit: scrollsCodeOnly },
  { name: "targets are large and nothing is cut off", visit: looksRight },
  { name: "bars stand still with reduced motion", visit: staysCalm },
  { name: "the bubbles turn dark", visit: turnsDark },
];

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    const setting: Setting = { look, ...UPRIGHT, colorScheme: "light", signedIn: true };
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const { name, visit } of CHECKS) {
      test(name, async () => {
        const faults = await onPhone(browser, setting, async (page, mac) => {
          await openChat(page);
          await visit(page, mac);
        });
        assert.deepEqual(faults, []);
      });
    }
  });
}
