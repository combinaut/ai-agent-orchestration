import type { ChatItem } from "#app/types/ChatItem.ts";
import { cutOff } from "#browser/looks.ts";
import { leaveAndReturn, LOOKS, onPhone, settled, type Setting, topOf } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import { full } from "#test/agents/sample.ts";
import { LINKS } from "#test/chat/links.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page, Route } from "playwright-core";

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
  assert.ok(first, "no words at the line");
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

const clearedAfter = (leave: (page: Page) => Promise<unknown>) => async (page: Page, mac: Mac) => {
  await readUp(page);
  mac.chat.page = {
    ...mac.chat.page,
    generation: "cleared",
    items: [],
    before: null,
    status: "Cleared",
  };
  await leave(page);
  await page.locator(".chat-now-first").waitFor();
  assert.equal(await page.locator("[data-item]").count(), 0);
};

async function visitPrs(page: Page) {
  await page.getByRole("button", { name: "PRs", exact: true }).tap();
  await page.locator(".chat").waitFor({ state: "detached" });
  await page.waitForTimeout(1_100);
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
}

/** The page comes in a little smaller. Here it stays so until `finish`. */
async function holdComingIn(page: Page) {
  await page.evaluate(() => {
    const { animate } = Element.prototype;
    Element.prototype.animate = function held(...how) {
      const coming = animate.apply(this, how);
      coming.pause();

      return coming;
    };
  });

  return () =>
    page.evaluate(() => {
      const held = document.getAnimations().filter((one) => one.playState === "paused");
      held.forEach((one) => one.finish());

      return held.length;
    });
}

async function keepsPlaceWhileComingIn(page: Page, mac: Mac) {
  const long = `Long words. ${"word ".repeat(1_500)}`;
  mac.chat.send({ items: [said("long", long)], generation: "long", before: null });
  await wordsOf(page, "Long words.").waitFor({ state: "attached" });
  await scrollBy(page, -500);
  await nextFrames(page);
  const finish = await holdComingIn(page);
  await assertStays(page, "Long words.", async () => {
    await page.getByRole("button", { name: "PRs", exact: true }).tap();
    await page.getByRole("button", { name: "Agents", exact: true }).tap();
    await wordsOf(page, "Long words.").waitFor({ state: "attached" });
    await add(page, mac, "new");
    await nextFrames(page);
    assert.equal(await finish(), 1);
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

const LONG = "worker-history-verification-with-a-long-name";
const MODEL = "claude-opus-5-6";
/** The sizes of text that iOS offers reach 310%. */
const TEXT_SIZES = [100, 115, 135, 140, 150, 185, 200, 235, 252, 275, 310];
const BAR_LOOKS = [
  { width: 402, height: 874, camera: 0 },
  { width: 874, height: 402, camera: 0 },
  { width: 874, height: 402, camera: 62 },
];

/** Names what is cut, covered or out of place in the bar. */
const barFaults = (page: Page) =>
  page.locator(".kit-push-open .kit-bar").evaluate((bar) => {
    const boxOf = (part: string) =>
      bar.querySelector(part)?.getBoundingClientRect() ?? new DOMRect();
    const text = bar.querySelector(".chat-ai");
    const [line, title, more] = [boxOf(".kit-bar-sub"), boxOf("h2"), boxOf(".chat-more")];
    const isBeside = line.right <= more.left || line.top >= more.bottom;
    const edges = [...bar.querySelectorAll(".kit-bar-names, h2")].map((part) => {
      const { borderLeftWidth, paddingLeft } = getComputedStyle(part);

      return parseFloat(borderLeftWidth) + parseFloat(paddingLeft);
    });
    const isApart = line.top >= title.bottom - 1 || line.left >= title.right;
    const faults = {
      cut:
        !text || text.scrollWidth > text.clientWidth || text.scrollHeight > text.clientHeight + 1,
      outside: line.left < 0 || line.right > innerWidth,
      "over the name": !isApart,
      "over the button": !isBeside,
      "over the words": line.bottom > bar.getBoundingClientRect().bottom,
      "a bar or gap before the name": edges.some((edge) => edge > 0),
      "no name": title.width < 60,
    };

    return Object.entries(faults).flatMap(([name, isWrong]) => (isWrong ? [name] : []));
  });

/** Names the faults of the bar in each look and size of text. */
async function faultsOfSizes(page: Page) {
  const faults: string[] = [];

  for (const { camera, ...look } of BAR_LOOKS) {
    /* oxlint-disable no-await-in-loop */
    await page.setViewportSize(look);

    for (const size of TEXT_SIZES) {
      await page.evaluate(
        ([percent, inset]) => {
          document.documentElement.style.fontSize = `${percent}%`;

          for (const part of document.querySelectorAll<HTMLElement>(".safe-areas")) {
            part.style.setProperty("--k-safe-area-left", `${inset}px`);
            part.style.setProperty("--k-safe-area-right", `${inset}px`);
          }
        },
        [size, camera] as const,
      );
      const place = `${look.width} px, camera ${camera}, ${size}%`;
      faults.push(...(await barFaults(page)).map((fault) => `${place}: ${fault}`));
    }
    /* oxlint-enable no-await-in-loop */
  }

  await page.evaluate(() => document.documentElement.style.removeProperty("font-size"));
  await page.setViewportSize({ width: 402, height: 874 });

  return faults;
}

async function namesTheAi(page: Page, mac: Mac) {
  await page.setViewportSize({ width: 402, height: 874 });
  const [group] = full.groups;
  assert.ok(group && full.coordinator);
  const model = { model: MODEL, family: full.coordinator.family };
  const architect = group.architect && { ...group.architect, ...model };
  const workers = group.workers.map((worker) => ({ ...worker, ...model, name: LONG }));
  const coordinator = { ...full.coordinator, ...model };
  const groups = [{ ...group, architect, workers }];
  mac.chat.tell("agents", JSON.stringify({ ...full, rev: 99, coordinator, groups }));
  const faults: string[] = [];

  for (const [at, name] of [coordinator.name, architect?.name ?? "", LONG].entries()) {
    /* oxlint-disable no-await-in-loop */
    await page.locator(".kit-push-open .kit-push-back").tap();
    await page.locator(".kit-push-open").waitFor({ state: "detached" });
    await page.locator(".kit-row button").nth(at).tap();
    await page.locator(".kit-push-open h2", { hasText: name }).waitFor();
    await settled(page);
    const line = page.locator(".kit-push-open .kit-bar-sub");
    assert.equal((await line.innerText()).trim(), "Claude · opus-5-6");

    faults.push(...(await faultsOfSizes(page)).map((fault) => `${name}, ${fault}`));
    /* oxlint-enable no-await-in-loop */
  }

  assert.deepEqual(faults, []);
}

async function keepsTheAiShort(page: Page, mac: Mac) {
  const { coordinator } = full;
  assert.ok(coordinator);
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "310%";
  });
  const model = `claude-${"opus-".repeat(20)}`;
  mac.chat.tell(
    "agents",
    JSON.stringify({ ...full, rev: 99, coordinator: { ...coordinator, model } }),
  );
  const line = page.locator(".kit-push-open .chat-ai", { hasText: "opus-opus" });
  await line.waitFor();
  const rows = await line.evaluate(
    (part) => part.getBoundingClientRect().height / parseFloat(getComputedStyle(part).lineHeight),
  );
  assert.equal(Math.round(rows), 2);
}

async function opensWhatItShows(page: Page, mac: Mac) {
  const asked: string[] = [];
  await page.context().route(/^https:/, (route) => {
    asked.push(route.request().url());
    return route.fulfill({ body: "" });
  });
  const items = LINKS.map(([text], at) => said(`link${at}`, text));
  mac.chat.send({ items, generation: "links" });
  const links = page.locator(".chat a");
  const targets = LINKS.flatMap(([, , addresses]) => addresses);
  await page.waitForFunction(
    (count) => document.querySelectorAll(".chat a").length === count,
    targets.length,
  );
  assert.deepEqual(
    (await links.allTextContents()).map((text) => text.trim()),
    targets,
  );

  for (const [at, target] of targets.entries()) {
    /* oxlint-disable no-await-in-loop */
    const opened = page.context().waitForEvent("page");
    await links.nth(at).evaluate((link) => (link as HTMLAnchorElement).click());
    const other = await opened;
    await other.waitForURL(/^https:/);
    await other.close();
    assert.equal(asked.at(-1), new URL(target).href.replace(/#.*/, ""));
    /* oxlint-enable no-await-in-loop */
  }

  assert.equal(asked.length, targets.length);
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

  for (const group of [".chat-mine", ".chat-now-text", ".chat-fold"]) {
    // oxlint-disable-next-line no-await-in-loop
    assert.ok((await page.locator(group).count()) > 0, `no ${group}`);
  }

  assert.equal(dark.length, light.length);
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

/** The stream of the other device brings nothing, so only old words can stand there. */
async function clearsForAnotherDevice(page: Page) {
  await page.route("**/api/stream", () => {});
  await page.route("**/api/session", (route) =>
    route.fulfill({ json: { signed_in: true, csrf: "t", seconds_left: 300, device: "other" } }),
  );
  await leaveAndReturn(page, 0);
  await page.locator(".kit-push-open").waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Agents", exact: true }).waitFor();
  assert.equal(await page.locator("[data-item]").count(), 0);
  assert.equal(await page.locator(".kit-row button").count(), 0);
}

/** Holds each request to this path until `release`, which answers it with this status. */
async function holdBack(page: Page, path: string, status: number) {
  const held: Route[] = [];
  await page.route(`**${path}`, (route) => void held.push(route));

  return {
    held,
    release: () => Promise.all(held.splice(0).map((route) => route.fulfill({ status }))),
  };
}

async function signsOutOnlyItself(page: Page) {
  await page.getByRole("button", { name: /^More/ }).tap();
  await page.getByRole("button", { name: /^Safety/ }).tap();
  await settled(page);
  const { held, release } = await holdBack(page, "/signout", 410);
  await page.getByRole("button", { name: "Sign out" }).tap();
  await until(() => held.length === 1);
  await page.route("**/api/session", (route) =>
    route.fulfill({ json: { signed_in: true, csrf: "t2", seconds_left: 300, device: "other" } }),
  );
  await page.route("**/api/chat", (route) => route.fulfill({ status: 410 }), { times: 1 });
  const switched = page.waitForRequest("**/api/stream");
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await switched;
  await release();
  await page.waitForTimeout(500);
  assert.equal(held.length, 0);
  assert.equal(await page.getByRole("button", { name: "Agents", exact: true }).count(), 1);
}

async function staysOpenAfterASwitch(page: Page, mac: Mac) {
  await openChat(page);
  const { held } = await holdBack(page, "/api/chat/earlier", 401);
  mac.chat.send({ items: [said("far")], before: "far" });
  await until(() => held.length === 1);
  const [late] = held.splice(0);
  await page.route("**/api/session", (route) =>
    route.fulfill({ json: { signed_in: true, csrf: "t2", seconds_left: 300, device: "other" } }),
  );
  const switched = page.waitForRequest("**/api/stream");
  await page.evaluate(() => {
    dispatchEvent(new PageTransitionEvent("pagehide"));
    dispatchEvent(new PageTransitionEvent("pageshow"));
  });
  await switched;
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.locator("[data-item]").first().waitFor();
  await settled(page);
  await late?.fulfill({ status: 401 });
  await page.waitForTimeout(500);
  assert.equal(await page.locator("[data-item]").count(), 1);
}

async function clearsWithAnOpenGap(page: Page, mac: Mac) {
  await openChat(page);
  const { held, release } = await holdBack(page, "/api/chat/earlier", 409);
  mac.chat.send({ items: [said("far")], before: "far" });
  await until(() => held.length === 1);
  mac.chat.send({ generation: "cleared", items: [], before: null, status: "Cleared" });
  await page.locator("[data-item]").first().waitFor({ state: "detached" });
  await release();
  await page.waitForTimeout(300);
  assert.equal(await page.locator("[data-item]").count(), 0);
}

async function until(isDone: () => boolean) {
  for (let left = 100; left > 0 && !isDone(); left -= 1) {
    // oxlint-disable-next-line no-await-in-loop
    await new Promise((done) => setTimeout(done, 20));
  }

  assert.ok(isDone());
}

const REFUSALS = [
  { name: "a late sign-out does not end another session", visit: signsOutOnlyItself },
  {
    name: "a late refusal does not close the chat of another session",
    visit: staysOpenAfterASwitch,
  },
  { name: "a cleared agent stays empty when its gap is refused", visit: clearsWithAnOpenGap },
];

const SMALL_VIEWS = [
  { width: 844, height: 390 },
  { width: 667, height: 375 },
];

const shownItems = (page: Page) =>
  page
    .locator(`${PAGE} [data-item]`)
    .evaluateAll((items) => items.map((item) => item.getAttribute("data-item")));

async function showsFirstWords(page: Page, mac: Mac) {
  const first = ["one", "two", "three"].map((id) => said(id, id));
  mac.chat.page = { ...mac.chat.page, generation: "first", items: [], before: null };
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "310%";
  });
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.locator(".chat-now").waitFor();
  await settled(page);
  await page.locator(".chat").evaluate((chat) => {
    chat.style.minHeight = "800px";
  });
  await nextFrames(page);
  await scrollBy(page, -500);
  await nextFrames(page);
  assert.ok((await fromEnd(page)) > 12, "the empty page scrolls");

  for (const items of [first, [...first, said("four", "four")]]) {
    /* oxlint-disable no-await-in-loop */
    mac.chat.send({ items });
    await page.waitForTimeout(200);
    const ids = items.map(({ id }) => id);
    assert.deepEqual(await shownItems(page), ids);
    assert.ok((await fromEnd(page)) <= 1);
    assert.equal(await jump(page).count(), 0);
    /* oxlint-enable no-await-in-loop */
  }
}

async function showsNesting(page: Page, mac: Mac) {
  const nested = said("nested", "- Mac\n  - Restart\n- Phone\n  - Reconnect");
  mac.chat.send({ items: [...mac.chat.page.items, nested] });
  await page.locator('[data-item="nested"]').waitFor({ state: "attached" });
  const lefts = await page
    .locator('[data-item="nested"] li')
    .evaluateAll((entries) => entries.map((entry) => entry.getBoundingClientRect().left));
  const [outer = NaN, restart = NaN, phone, reconnect] = lefts;
  assert.ok(restart - outer >= 12, `${lefts}`);
  assert.deepEqual([phone, reconnect], [outer, restart]);
}

const CHECKS: { name: string; visit: (page: Page, mac: Mac) => Promise<void> }[] = [
  { name: "it opens at the end and follows it", visit: follows },
  { name: "a reader holds the place until Jump to now", visit: holds },
  { name: "the bar names the AI in full", visit: namesTheAi },
  { name: "a long AI takes two lines", visit: keepsTheAiShort },
  { name: "each link opens the address it shows", visit: opensWhatItShows },
  { name: "a run opens and closes under the finger", visit: holdsForFolds },
  { name: "an event opens under the finger and stays", visit: holdsForEvents },
  { name: "a turn keeps the end and the place", visit: holdsForTurns },
  { name: "a return keeps the place", visit: holdsForReturns },
  { name: "a cleared agent shows no words after another tab", visit: clearedAfter(visitPrs) },
  {
    name: "a cleared agent shows no words after another app",
    visit: clearedAfter((page) => leaveAndReturn(page, 60_000)),
  },
  { name: "another device finds no words", visit: clearsForAnotherDevice },
  { name: "another tab keeps the place", visit: keepsPlaceOverTabs },
  { name: "a page that comes in keeps the place", visit: keepsPlaceWhileComingIn },
  { name: "code moves sideways, the page does not", visit: scrollsCodeOnly },
  { name: "a nested list is indented", visit: showsNesting },
  { name: "targets are large and nothing is cut off", visit: looksRight },
  { name: "bars stand still with reduced motion", visit: staysCalm },
  { name: "the bubbles turn dark", visit: turnsDark },
];

function testRefusals(setting: Setting, browser: () => Browser) {
  for (const { name, visit } of REFUSALS) {
    test(name, async () => {
      const faults = await onPhone(browser(), setting, visit);
      assert.deepEqual(
        faults.filter((fault) => !fault.includes("Failed to load resource")),
        [],
      );
    });
  }
}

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

    testRefusals(setting, () => browser);

    for (const view of SMALL_VIEWS) {
      test(`the first words are followed after a scroll at ${view.width} px`, async () => {
        const faults = await onPhone(browser, { ...setting, ...view }, showsFirstWords);
        assert.deepEqual(faults, []);
      });
    }
  });
}
