import type { ChatItem } from "#app/types/ChatItem.ts";
import { leaveAndReturn, LOOKS, onPhone, settled, type Setting, topOf } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import { full } from "#test/agents/sample.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const PAGE = ".kit-push-open .k-page";
const MOST_ITEMS = 256;
const WINDOW = 20;

const said = (at: number): ChatItem => ({
  id: `n${at}`,
  kind: "Agent",
  text: `number ${at} ${"word ".repeat(at % 30)}`,
  call: null,
});
const windowFrom = (from: number) => Array.from({ length: WINDOW }, (_, at) => said(from + at));

const words = (page: Page, text: string | RegExp) => page.locator(".chat").getByText(text).first();
const now = (page: Page) => page.locator(".chat-now");
const jump = (page: Page) => page.getByRole("button", { name: "Jump to now" });
const count = (page: Page) => page.locator(".chat [data-item]").count();
const fromEnd = (page: Page) =>
  page
    .locator(PAGE)
    .evaluate((box) => Math.round(box.scrollHeight - box.clientHeight - box.scrollTop));
const nextFrames = (page: Page) =>
  page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
  );

const rowOf = (page: Page, at: number) => page.locator(".kit-row button").nth(at);

async function openChat(page: Page) {
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await rowOf(page, 0).tap();
  await page.locator(".chat-mine").first().waitFor();
  await settled(page);
}

/** Sends windows that overlap by half, and waits for each. */
async function goOn(page: Page, mac: Mac, { from, to }: { from: number; to: number }) {
  for (let at = from; at <= to; at += WINDOW / 2) {
    mac.chat.send({
      items: windowFrom(at),
      generation: "long",
      before: `b${at}`,
      status: `at ${at}`,
    });
    // oxlint-disable-next-line no-await-in-loop
    await now(page).getByText(`at ${at}`, { exact: true }).waitFor({ state: "attached" });
  }

  await nextFrames(page);
}

async function forgetsAtTheEnd(page: Page, mac: Mac) {
  await goOn(page, mac, { from: 1_000, to: 1_200 });
  assert.equal(await count(page), 220);

  for (let at = 1_210; at <= 1_500; at += 10) {
    // oxlint-disable-next-line no-await-in-loop
    await goOn(page, mac, { from: at, to: at });
    // oxlint-disable-next-line no-await-in-loop
    assert.ok((await count(page)) <= MOST_ITEMS);
    // oxlint-disable-next-line no-await-in-loop
    assert.ok((await fromEnd(page)) <= 1, `not at the end after ${at}`);
  }

  await words(page, /^number 1519 /).waitFor();
}

async function holdOn(page: Page, text: RegExp) {
  await words(page, text).evaluate((part) => part.scrollIntoView({ block: "center" }));
  await jump(page).waitFor();
  await nextFrames(page);

  return topOf(words(page, text));
}

async function forgetsUnderAReader(page: Page, mac: Mac) {
  await goOn(page, mac, { from: 1_000, to: 1_100 });
  const held = /^number 1050 /;
  const top = await holdOn(page, held);
  await goOn(page, mac, { from: 1_110, to: 1_500 });
  assert.ok((await count(page)) <= MOST_ITEMS);
  assert.ok(Math.abs((await topOf(words(page, held))) - top) <= 1.5);
  assert.equal(await words(page, "Newer steps are not shown here.").count(), 1);

  await jump(page).tap();
  await words(page, /^number 1519 /).waitFor();
  await jump(page).waitFor({ state: "detached" });
  assert.ok((await fromEnd(page)) <= 1);
  assert.equal(await count(page), WINDOW);
}

async function forgetsBelowEarlierSteps(page: Page, mac: Mac) {
  await goOn(page, mac, { from: 1_000, to: 1_200 });
  const button = page.locator(".chat-earlier");

  for (let from = 980; from >= 900; from -= WINDOW) {
    mac.chat.older = { ...mac.chat.page, items: windowFrom(from), before: `b${from}` };
    const first = new RegExp(`^number ${from + WINDOW} `);
    // oxlint-disable-next-line no-await-in-loop
    await button.evaluate((part) => part.scrollIntoView({ block: "center" }));
    // oxlint-disable-next-line no-await-in-loop
    await nextFrames(page);
    // oxlint-disable-next-line no-await-in-loop
    const top = await topOf(words(page, first));
    // oxlint-disable-next-line no-await-in-loop
    await button.tap();
    // oxlint-disable-next-line no-await-in-loop
    await words(page, new RegExp(`^number ${from} `)).waitFor({ state: "attached" });
    // oxlint-disable-next-line no-await-in-loop
    await nextFrames(page);
    // oxlint-disable-next-line no-await-in-loop
    assert.ok(Math.abs((await topOf(words(page, first))) - top) <= 1.5, `moved at ${from}`);
    // oxlint-disable-next-line no-await-in-loop
    assert.ok((await count(page)) <= MOST_ITEMS);
  }

  assert.equal(await words(page, "Newer steps are not shown here.").count(), 1);
}

async function outlivesAStream(page: Page, mac: Mac) {
  const asked = mac.chat.choices.length;
  mac.chat.drop();
  await now(page).getByText("Reconnecting…").waitFor();
  await page.locator(".chat.kit-stale").waitFor();
  await page.locator(".chat:not(.kit-stale)").waitFor({ timeout: 10_000 });
  assert.equal(mac.chat.choices.length, asked + 1);
  assert.equal(await now(page).innerText(), mac.chat.page.status);
}

async function asksAgainAfterAReturn(page: Page, mac: Mac) {
  mac.chat.isSlow = true;
  const text = await leaveAndReturn(page, 60_000);
  assert.doesNotMatch(text, new RegExp(mac.chat.page.status));
  await now(page).getByText("Connecting…").waitFor();
  await page.locator(".chat.kit-stale").waitFor();
  mac.chat.send({ status: "Back at work" });
  await now(page).getByText("Back at work").waitFor();
  assert.equal(await page.locator(".chat.kit-stale").count(), 0);
}

async function waitsForASlowMac(page: Page, mac: Mac) {
  mac.chat.isSlow = true;
  const taken = page.waitForResponse((response) => response.url().endsWith("/api/chat"));
  mac.chat.drop();
  await (await taken).finished();
  await now(page).getByText("Connecting…").waitFor();
  await nextFrames(page);
  assert.equal(await now(page).innerText(), "Connecting…");
}

async function opensTheSecondAgent(page: Page, mac: Mac) {
  await page.locator(".kit-push-open .kit-push-back").tap();
  await settled(page);
  await rowOf(page, 1).tap();
  await page.locator(".chat-mine").first().waitFor();
  assert.equal(mac.chat.choices.length, 2);
  assert.notEqual(mac.chat.choices[0], mac.chat.choices[1]);
  assert.equal(await now(page).innerText(), mac.chat.page.status);
}

async function keepsWordsOfAGoneAgent(page: Page, mac: Mac) {
  const top = await topOf(page.locator(".chat-mine").last());
  const without = { ...full, rev: 99, coordinator: null, groups: [], others: [] };
  mac.chat.tell("agents", JSON.stringify(without));
  mac.chat.row = null;
  mac.chat.send();
  await now(page).getByText("This agent is no longer in the list.").waitFor();
  assert.ok(Math.abs((await topOf(page.locator(".chat-mine").last())) - top) <= 1.5);
  await page.locator(PAGE).evaluate((box) => box.scrollBy(0, -300));
  await page.getByText("Not live").waitFor();
  const mark = await page.locator(".chat-old").boundingBox();
  assert.ok(mark && mark.x + mark.width <= 390, "the mark leaves the screen");
}

async function goesOnWithTheSuccessor(page: Page, mac: Mac) {
  await page.locator(PAGE).evaluate((box) => box.scrollBy(0, -300));
  await jump(page).waitFor();
  const top = await topOf(page.locator(".chat-mine").last());
  const coordinator = { ...full.coordinator, id: "next", name: "Coordinator two" };
  mac.chat.tell("agents", JSON.stringify({ ...full, rev: 99, coordinator }));
  mac.chat.row = "next";
  const handover: ChatItem = { id: "h", kind: "Handover", text: "Another session.", call: null };
  mac.chat.send({ items: [handover, said(1)], generation: "g2", before: null });
  await page.locator(".kit-push-open h2", { hasText: "Coordinator two" }).waitFor();
  assert.ok(Math.abs((await topOf(page.locator(".chat-mine").last())) - top) <= 1.5);
  assert.equal(await page.locator(".chat.kit-stale").count(), 0);
  await jump(page).tap();
  await words(page, "Another session.").waitFor();

  mac.chat.drop();
  await page.locator(".chat.kit-stale").waitFor();
  await page.locator(".chat:not(.kit-stale)").waitFor({ timeout: 10_000 });
  assert.equal(mac.chat.choices.at(-1), "next");
  assert.equal(await words(page, "Another session.").count(), 1);
}

async function tellsOfANewSession(page: Page, mac: Mac) {
  await page.locator(PAGE).evaluate((box) => box.scrollTo(0, 200));
  await jump(page).waitFor();
  const handover: ChatItem = { id: "h", kind: "Handover", text: "Another session.", call: null };
  mac.chat.send({ items: [handover, said(1)], generation: "g2", before: null });
  await words(page, "A new session took over.").waitFor({ state: "attached" });
  assert.ok((await page.locator(".chat-mine").count()) > 0);
  await jump(page).tap();
  await words(page, "Another session.").waitFor();
  assert.equal(await page.locator(".chat-mine").count(), 0);
}

async function losesAllAtSignOut(page: Page, mac: Mac) {
  const mine = await page.locator(".chat-mine").first().innerText();
  mac.chat.tell("locked", "null");
  await page.locator(".chat").waitFor({ state: "detached" });
  assert.equal((await page.content()).includes(mine), false);
}

async function healsAfterDamage(page: Page, mac: Mac) {
  mac.chat.tell("chat", "{");
  await now(page).getByText("The Mac sent data that cannot be read.").waitFor();
  assert.ok((await page.locator(".chat-mine").count()) > 0);
  await now(page).getByText(mac.chat.page.status).waitFor();
  assert.equal(mac.chat.choices.length, 2);
}

const CHECKS: { name: string; visit: (page: Page, mac: Mac) => Promise<void> }[] = [
  { name: "old items leave at the end without a jump", visit: forgetsAtTheEnd },
  { name: "a reader keeps the place while the memory is full", visit: forgetsUnderAReader },
  {
    name: "earlier steps push out the newest ones without a jump",
    visit: forgetsBelowEarlierSteps,
  },
  { name: "a new stream brings the conversation back", visit: outlivesAStream },
  { name: "a return marks the words until a new page comes", visit: asksAgainAfterAReturn },
  { name: "a choice that the Mac took is no failure", visit: waitsForASlowMac },
  { name: "two fast choices end at the second agent", visit: opensTheSecondAgent },
  { name: "a gone agent leaves its words in place", visit: keepsWordsOfAGoneAgent },
  { name: "the page goes on with the successor", visit: goesOnWithTheSuccessor },
  { name: "a new session waits for a reader", visit: tellsOfANewSession },
  { name: "a sign-out takes every word away", visit: losesAllAtSignOut },
  { name: "a damaged event is named and heals", visit: healsAfterDamage },
];

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    const setting: Setting = { look, width: 390, colorScheme: "light", signedIn: true };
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
