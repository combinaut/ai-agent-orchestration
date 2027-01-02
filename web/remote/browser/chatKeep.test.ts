import type { ChatItem } from "#app/types/ChatItem.ts";
import { leaveAndReturn, LOOKS, onPhone, settled, type Setting } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import { full } from "#test/agents/sample.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const PAGE = ".kit-push-open .k-page";
const ROW = ".kit-row button";
const BACK = ".kit-push-open .kit-push-back";

const said = (name: string, at: number): ChatItem => ({
  id: `${name}${at}`,
  kind: "Agent",
  text: `${name} number ${at} ${"word ".repeat(at % 30)}`,
  call: null,
});
const logOf = (name: string, count: number) =>
  Array.from({ length: count }, (_, at) => said(name, at));

const item = (page: Page, id: string) => page.locator(`[data-item=${id}]`);
const tab = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

/** Clicks a part, if one is named, and tells what the page shows in the next frame, in its own pixels. */
const lookAfter = (page: Page, selector?: string, at = 0) =>
  page.evaluate(
    async ([part, index]) => {
      if (part) {
        document.querySelectorAll<HTMLElement>(part)[index]?.click();
      }

      await new Promise(requestAnimationFrame);
      const box = document.querySelector(".kit-push-open .k-page");

      if (!box) {
        throw new Error("no open page");
      }

      const room = box.getBoundingClientRect();
      const scale = room.height / box.clientHeight;
      const items = [...box.querySelectorAll<HTMLElement>("[data-item]")];
      const first = items.find((one) => one.getBoundingClientRect().bottom > room.top + 120);
      const ids = items.map(({ dataset }) => dataset["item"] ?? "");
      const tops = items.map((one) => (one.getBoundingClientRect().top - room.top) / scale);

      return {
        ids,
        tops,
        first: first ? items.indexOf(first) : -1,
        left: box.scrollHeight - box.clientHeight - box.scrollTop,
        hasFirstSpinner: box.querySelector(".chat-now-first") !== null,
      };
    },
    [selector, at] as const,
  );

type Look = Awaited<ReturnType<typeof lookAfter>>;

/** The words of `old` stand at their place. */
function assertSame(now: Look, old: Look) {
  assert.deepEqual(now.ids, old.ids);
  const [top, oldTop] = [now.tops[old.first] ?? NaN, old.tops[old.first] ?? NaN];
  assert.ok(Math.abs(top - oldTop) <= 1.5, `${oldTop} became ${top}`);
  assert.equal(now.hasFirstSpinner, false);
}

async function openFirst(page: Page, mac: Mac) {
  mac.chat.startLog(logOf("a", 300), 100);
  await tab(page, "Agents").tap();
  await page.locator(ROW).first().tap();
  await item(page, "a299").waitFor({ state: "attached" });
  await settled(page);
  await page.waitForTimeout(500);
}

async function read(page: Page) {
  await page.locator(PAGE).evaluate((box) => {
    box.scrollTop = box.scrollHeight * 0.6;
  });
  await page.getByRole("button", { name: "Jump to now" }).waitFor();
  await page.waitForTimeout(500);
}

async function goBack(page: Page) {
  await page.locator(BACK).tap();
  await settled(page);
  await page.locator(".chat").waitFor({ state: "detached" });
}

async function openSecond(page: Page, mac: Mac) {
  await goBack(page);
  mac.chat.startLog(logOf("m", 20), 20);
  await page.locator(ROW).nth(1).tap();
  await item(page, "m19").waitFor({ state: "attached" });
  await settled(page);
  assert.equal(await page.locator("[data-item^=a]").count(), 0);
  await goBack(page);
}

/** Ways to leave the open chat, and the tap that comes back to it. */
const WAYS: Record<string, (page: Page, mac: Mac) => Promise<string | undefined>> = {
  async "the list"(page) {
    await goBack(page);

    return ROW;
  },
  async "another agent"(page, mac) {
    await openSecond(page, mac);

    return ROW;
  },
  async "another tab"(page) {
    await tab(page, "PRs").tap();
    await page.locator(".chat").waitFor({ state: "detached" });

    return ".kit-tabs button:nth-of-type(2)";
  },
  async "another app for a minute"(page) {
    await leaveAndReturn(page, 60_000);

    return undefined;
  },
};

/** The Mac is silent at the return, so only kept words can stand there. */
const comesBack =
  (leave: (typeof WAYS)[string], isReading: boolean) => async (page: Page, mac: Mac) => {
    await openFirst(page, mac);

    if (isReading) {
      await read(page);
    }

    const old = await lookAfter(page);
    const way = await leave(page, mac);
    mac.chat.isSlow = true;
    assertSame(await lookAfter(page, way), old);
    await settled(page);
    await page.waitForTimeout(1_100);
    assertSame(await lookAfter(page), old);

    mac.chat.isSlow = false;
    mac.chat.startLog(logOf("a", 340), 100);
    mac.chat.send();
    await item(page, "a339").waitFor({ state: "attached" });
    const now = await lookAfter(page);
    assert.deepEqual(now.ids, [
      ...old.ids,
      ...logOf("a", 340)
        .slice(300)
        .map(({ id }) => id),
    ]);

    if (isReading) {
      assertSame({ ...now, ids: old.ids }, old);
    } else {
      assert.ok(now.left <= 1, `${now.left} px from the end`);
    }
  };

async function replacesAnotherConversation(page: Page, mac: Mac) {
  await openFirst(page, mac);
  await read(page);
  await goBack(page);
  mac.chat.isSlow = true;
  const { ids } = await lookAfter(page, ROW);
  assert.ok(ids.length > 0 && ids.every((id) => id.startsWith("a")));
  await page.waitForTimeout(500);
  mac.chat.startLog(logOf("m", 60), 60);
  mac.chat.send({ generation: "cleared" });
  await item(page, "m59").waitFor({ state: "attached" });
  const now = await lookAfter(page);
  assert.deepEqual(
    now.ids,
    logOf("m", 60).map(({ id }) => id),
  );
  assert.ok(now.left <= 1);
  await page.getByRole("button", { name: "Jump to now" }).waitFor({ state: "detached" });
}

async function goesOnWithASuccessor(page: Page, mac: Mac) {
  await openFirst(page, mac);
  await read(page);
  const old = await lookAfter(page);
  await goBack(page);
  const coordinator = { ...full.coordinator, id: "next", name: "Coordinator two" };
  mac.chat.tell("agents", JSON.stringify({ ...full, rev: 99, coordinator }));
  await page.locator(ROW).first().getByText("Coordinator two").waitFor();
  mac.chat.isSlow = true;
  assertSame(await lookAfter(page, ROW), old);
}

async function hidesWordsUntilTheUnlock(page: Page, mac: Mac) {
  await openFirst(page, mac);
  await read(page);
  const old = await lookAfter(page);
  const isIn = Promise.withResolvers<void>();
  await page.route("**/api/session", async (route) => {
    await isIn.promise;
    await route.continue();
  });
  mac.chat.tell("locked", "null");
  await page.locator(".kit-signin").waitFor();
  assert.equal((await page.content()).includes("a number"), false);

  mac.chat.isSlow = true;
  isIn.resolve();
  await page.locator(ROW).first().waitFor();
  await page.locator(".kit-signin").waitFor({ state: "detached" });
  assertSame(await lookAfter(page, ROW), old);
}

async function forgetsAfterASignOut(page: Page, mac: Mac) {
  await openFirst(page, mac);
  await goBack(page);
  await page.route("**/api/session", (route) =>
    route.fulfill({ json: { signed_in: true, csrf: "t", seconds_left: 300, device: "new" } }),
  );
  mac.chat.isSlow = true;
  mac.chat.tell("locked", "null");
  await page.locator(ROW).first().waitFor({ state: "detached" });
  await page.locator(ROW).first().waitFor();
  await lookAfter(page, ROW);
  await page.waitForTimeout(500);
  assert.equal(await words(page), 0);
}

const words = (page: Page) => page.locator("[data-item^=a]").count();

async function waitsForTheMac(page: Page, mac: Mac) {
  await openFirst(page, mac);
  await read(page);
  const old = await lookAfter(page);
  await goBack(page);
  const answer = Promise.withResolvers<void>();
  await page.route("**/api/session", async (route) => {
    await answer.promise;
    await route.continue();
  });
  mac.chat.isSlow = true;
  await leaveAndReturn(page, 60_000);
  assert.deepEqual((await lookAfter(page, ROW)).ids, []);
  await settled(page);
  answer.resolve();
  await item(page, "a299").waitFor({ state: "attached" });
  assertSame(await lookAfter(page), old);
}

async function staysHiddenOffline(page: Page, mac: Mac) {
  await openFirst(page, mac);
  await goBack(page);
  await page.route(/api\/(session|stream)/, (route) => route.abort());
  await leaveAndReturn(page, 60_000);
  await lookAfter(page, ROW);
  await page.waitForTimeout(1_000);
  assert.equal(await words(page), 0);
}

async function keepsNeighboursApart(page: Page, mac: Mac) {
  const { coordinator } = full;
  assert.ok(coordinator);
  const neighbours = ["Ann", "Bob"].map((name) =>
    Object.assign(structuredClone(coordinator), { id: name, seat: "same", name }),
  );
  const tell = (rev: number, others: typeof neighbours) =>
    mac.chat.tell(
      "agents",
      JSON.stringify({ ...full, rev, coordinator: null, groups: [], others }),
    );
  await tab(page, "Agents").tap();
  await page.locator(ROW).first().waitFor();
  tell(98, neighbours);
  await page.locator(ROW).nth(1).getByText("Bob").waitFor();
  await openFirst(page, mac);
  await goBack(page);
  tell(99, neighbours.slice(1));
  await page.locator(ROW).first().getByText("Bob").waitFor();
  mac.chat.isSlow = true;
  assert.deepEqual((await lookAfter(page, ROW)).ids, []);
}

async function dropsTheGapOfAClearedOne(page: Page, mac: Mac) {
  await openFirst(page, mac);
  await goBack(page);
  const [asked, answer] = [Promise.withResolvers<void>(), Promise.withResolvers<void>()];
  await page.route("**/api/chat/earlier", async (route) => {
    asked.resolve();
    await answer.promise;
    await route.fulfill({ status: 409 });
  });
  mac.chat.startLog(logOf("a", 500), 50);
  await page.locator(ROW).first().tap();
  await asked.promise;
  mac.chat.send({ generation: "cleared", items: [], before: null });
  await page.locator(".chat-now-first").waitFor();
  const answered = page.waitForResponse("**/api/chat/earlier");
  answer.resolve();
  await answered;
  await page.waitForTimeout(300);
  assert.equal(await words(page), 0);
}

/** Eight chats are kept, and none of them asks for anything while the list is open. */
async function costsNothingWhileClosed(page: Page, mac: Mac) {
  await openFirst(page, mac);
  await openSecond(page, mac);
  await page.waitForTimeout(500);
  await page.evaluate(() => {
    const work = { changes: 0, frames: 0 };
    Object.assign(window, { work });
    new MutationObserver((changes) => {
      work.changes += changes.length;
    }).observe(document.body, { childList: true, subtree: true, characterData: true });
    const ask = requestAnimationFrame;
    window.requestAnimationFrame = (done) => {
      work.frames += 1;

      return ask(done);
    };
  });
  const requests: string[] = [];
  page.on("request", (request) => requests.push(request.url()));
  await page.waitForTimeout(5_000);
  assert.deepEqual(requests, []);
  assert.deepEqual(await page.evaluate(() => Reflect.get(window, "work")), {
    changes: 0,
    frames: 0,
  });
}

const CHECKS: Record<string, (page: Page, mac: Mac) => Promise<void>> = {
  ...Object.fromEntries(
    Object.entries(WAYS).flatMap(([name, leave]) => [
      [`${name} and back stays at the end`, comesBack(leave, false)],
      [`${name} and back stays at the place`, comesBack(leave, true)],
    ]),
  ),
  "another conversation replaces the kept words": replacesAnotherConversation,
  "a successor shows the kept words": goesOnWithASuccessor,
  "kept words wait for the word of the Mac": waitsForTheMac,
  "kept words stay hidden without a network": staysHiddenOffline,
  "a neighbour in the seat gets no kept words": keepsNeighboursApart,
  "a cleared agent takes the gap with it": dropsTheGapOfAClearedOne,
  "a lock hides the words until the unlock": hidesWordsUntilTheUnlock,
  "a sign-out elsewhere forgets the words": forgetsAfterASignOut,
  "a kept chat costs nothing while it is closed": costsNothingWhileClosed,
};

/** The busy answer of the fake Mac, and the requests that a test stops. */
const EXPECTED = /status of (429|409)|api\/(session|stream)|ERR_FAILED|Failed to load resource/;

for (const look of ["ios", "android"] as const) {
  describe(look, { concurrency: 3 }, () => {
    let browser: Browser;
    const phone = { width: 393, height: 852, colorScheme: "light" } as const;
    const setting: Setting = { look, ...phone, signedIn: true };
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const [name, visit] of Object.entries(CHECKS)) {
      test(name, async () => {
        const faults = await onPhone(browser, setting, visit);
        assert.deepEqual(
          faults.filter((fault) => !EXPECTED.test(fault)),
          [],
        );
      });
    }
  });
}
