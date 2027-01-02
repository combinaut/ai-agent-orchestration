import { CANNOT_SEND } from "#app/chat/outbox.ts";
import { LOOKS, onPhone, settled, type Setting } from "#browser/phone.ts";
import type { Mac } from "#browser/server.ts";
import { full } from "#test/agents/sample.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";

const PAGE = ".k-page:has(> .chat)";
const PHONE = { width: 393, height: 852 };
type Clip = { x: number; y: number; width: number; height: number };
const SHAPES = {
  phone: PHONE,
  sideways: { width: 852, height: 393 },
  wide: { width: 1180, height: 820 },
};
const KEYBOARD_PX = 336;

const field = (page: Page) => page.getByRole("textbox");
const send = (page: Page) => page.getByRole("button", { name: "Send", exact: true });
const again = (page: Page) => page.getByRole("button", { name: "Send again" });
const jump = (page: Page) => page.getByRole("button", { name: "Jump to now" });
const mine = (page: Page, text: string) => page.locator(".chat-sent", { hasText: text });

async function enterChat(page: Page) {
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.getByText("Checking the landscape layout…").waitFor();
}

async function openChat(page: Page) {
  await enterChat(page);
  await settled(page);
}

async function say(page: Page, text: string) {
  await field(page).fill(text);
  await send(page).tap();
}

/** The keyboard covers the page: only the visible part gets smaller. */
const openKeyboard = (page: Page, px = KEYBOARD_PX) =>
  page.evaluate((height) => {
    const view = window.visualViewport ?? new VisualViewport();
    Object.defineProperty(view, "height", { configurable: true, value: innerHeight - height });
    view.dispatchEvent(new Event("resize"));
  }, px);

/** Presses Send without a wait for the other tab. */
const submit = (page: Page) =>
  page.evaluate(() => document.querySelector<HTMLFormElement>(".chat-say")?.requestSubmit());

/** Keeps the lock of all tabs. Returns what frees it and waits for the next in line. */
async function holdLock(page: Page) {
  const free = await page.evaluateHandle(
    () =>
      new Promise<() => void>((held) => {
        void navigator.locks.request(
          "orch-messages",
          () => new Promise<void>((done) => held(done)),
        );
      }),
  );

  return () =>
    free.evaluate(async (done) => {
      done();
      await navigator.locks.request("orch-messages", () => undefined);
    });
}

/** The page goes out of view and comes back. */
const visitAgain = (page: Page) =>
  page.evaluate(() => {
    dispatchEvent(new PageTransitionEvent("pagehide"));
    dispatchEvent(new PageTransitionEvent("pageshow"));
  });

const idOf = (mac: Mac) => mac.chat.inbox.sends[0]?.id ?? "";

const atEnd = (page: Page) =>
  page.waitForFunction((name) => {
    const box = document.querySelector(name);

    return box !== null && box.scrollHeight - box.clientHeight - box.scrollTop <= 1;
  }, PAGE);

const boxOf = async (page: Page, selector: string) => {
  const box = await page.locator(selector).first().boundingBox();
  assert.ok(box, selector);

  return { ...box, bottom: box.y + box.height, right: box.x + box.width };
};

/** The browser reports a refused or cut answer as an error, and so the style that a screenshot adds. */
const LOUD = new Set([
  "a busy Mac ends in Not sent, and the button sends the same id",
  "a lost reply makes no second message",
  "an agent that has ended gives the words back",
  "a draft and a waiting message go on with the successor, also over a reload",
  "a 401 keeps the draft and the message over the sign-in",
  "two open tabs lose no message and double none",
  "a lost reply and a busy Mac never end in Not sent",
  "a busy answer for one agent holds up no other agent",
  "a refused message comes back with the calm line",
  "a new yes of the Mac takes the refusal away",
  "a reader keeps the place when a line stands for a high box",
  "a late 401 to a message leaves the next session alone",
  "two open tabs that send one draft make one message",
  "a Mac that takes no messages gives the words back and ends no agent",
  "a full storage says so, and the draft stays over the lock screen",
  "a draft that a full storage did not take pushes out no message of another tab",
  "a sign-out in another tab clears a draft that was never stored",
  "a Mac without the routes and a cut question leave the choice to the owner",
  "no chat text shines through the box, the jump button or the gap above the tabs",
  "the jump button stands just above the tabs when the box does not float",
]);

/** The Mac puts another session into the seat of the open agent. */
function recycle(mac: Mac) {
  const coordinator = full.coordinator && { ...full.coordinator, id: "next", name: "Two" };
  mac.now.agents = { ...full, rev: 99, coordinator };
  mac.chat.tell("agents", JSON.stringify(mac.now.agents));
  mac.chat.row = "next";
  mac.chat.send();
}

const named = (page: Page, name: string) => page.locator(`.chat[aria-label$=" ${name}"]`).waitFor();

async function sendsOnlyOnce(mac: Mac) {
  const { rows, sends } = mac.chat.inbox;
  assert.deepEqual([rows.size, new Set(sends.map(({ id }) => id)).size], [1, 1]);
}

/** Leaves 2,048 characters in the storage of the origin. */
const fillStorage = (page: Page) =>
  page.evaluate(() => {
    let pad = "";

    for (let step = 2 ** 23; step >= 1; step /= 2) {
      try {
        localStorage.setItem("pad", pad + "x".repeat(step));
        pad += "x".repeat(step);
      } catch {
        // The next step is smaller.
      }
    }

    localStorage.setItem("pad", pad.slice(2_048));
  });

const CASES: Record<string, (page: Page, mac: Mac) => Promise<void>> = {
  "a message goes from Sending over Sent to Read": async (page, mac) => {
    assert.ok(await send(page).isDisabled());
    await say(page, "Add it.\nThen tell me.");
    await mine(page, "Add it.").getByText("Sent", { exact: true }).waitFor();
    assert.equal(await field(page).inputValue(), "");
    const id = idOf(mac);
    mac.chat.inbox.set(id, { waits: "busy" });
    await page.getByText("Sent · agent is working").waitFor();
    mac.chat.inbox.set(id, { state: "read", waits: null });
    await page.getByText("Read", { exact: true }).waitFor();
    assert.equal(mac.chat.inbox.sends.length, 1);
  },

  "a late message offers Send again under its id": async (page, mac) => {
    await say(page, "Hello");
    await page.getByText("Sent", { exact: true }).waitFor();
    const { sends } = mac.chat.inbox;
    mac.chat.inbox.set(idOf(mac), { waits: "late" });
    await page.getByText("Not read yet").waitFor();
    await again(page).tap();
    await page.getByText("Sent", { exact: true }).waitFor();
    assert.deepEqual([sends[1]?.id, sends[1]?.again], [sends[0]?.id, true]);
  },

  "a busy Mac ends in Not sent, and the button sends the same id": async (page, mac) => {
    mac.chat.inbox.next.push(503, 503, 503);
    await say(page, "Hello");
    await page.getByText("Sending…").waitFor();
    await page.getByText("Not sent").waitFor({ timeout: 15_000 });
    await again(page).tap();
    await page.getByText("Sent", { exact: true }).waitFor();
    assert.equal(new Set(mac.chat.inbox.sends.map(({ id }) => id)).size, 1);
  },

  "a lost reply makes no second message": async (page, mac) => {
    mac.chat.inbox.next.push("lost");
    await say(page, "Hello");
    await page.getByText("Sent", { exact: true }).waitFor();
    assert.equal(mac.chat.inbox.rows.size, 1);
  },

  "an agent that has ended gives the words back": async (page, mac) => {
    mac.chat.inbox.next.push(404);
    await say(page, "Hello");
    await page.getByText("This agent has ended").waitFor();
    assert.equal(await field(page).inputValue(), "Hello");
  },

  "a draft and a message stay over a reload": async (page) => {
    await say(page, "Hello");
    await page.getByText("Sent", { exact: true }).waitFor();
    await field(page).fill("Half a tho");
    await page.reload();
    await openChat(page);
    assert.equal(await field(page).inputValue(), "Half a tho");
    await mine(page, "Hello").waitFor();
  },

  "a draft and a waiting message go on with the successor, also over a reload": async (
    page,
    mac,
  ) => {
    mac.chat.inbox.next.push(503, 503);
    await say(page, "Hello");
    await field(page).fill("Half a tho");
    recycle(mac);
    await named(page, "Two");
    assert.equal(await field(page).inputValue(), "Half a tho");
    await mine(page, "Hello").getByText("Sending…").waitFor();
    await page.reload();
    await openChat(page);
    await named(page, "Two");
    assert.equal(await field(page).inputValue(), "Half a tho");
    await mine(page, "Hello").getByText("Sent", { exact: true }).waitFor();
    await sendsOnlyOnce(mac);
  },

  "a recycle during the reload keeps both": async (page, mac) => {
    await say(page, "Hello");
    await page.getByText("Sent", { exact: true }).waitFor();
    await field(page).fill("Half a tho");
    await page.goto("about:blank");
    recycle(mac);
    await page.goto(mac.url);
    await openChat(page);
    await named(page, "Two");
    assert.equal(await field(page).inputValue(), "Half a tho");
    await mine(page, "Hello").waitFor();
    await sendsOnlyOnce(mac);
  },

  "a 401 keeps the draft and the message over the sign-in": async (page, mac) => {
    mac.chat.inbox.next.push(503, 401);
    await say(page, "Hello");
    await field(page).fill("Half a tho");
    mac.now.signedIn = false;
    await page.getByRole("button", { name: "Sign in" }).waitFor();
    assert.equal(await page.locator(".chat").count(), 0);
    mac.now.signedIn = true;
    await page.reload();
    await openChat(page);
    assert.equal(await field(page).inputValue(), "Half a tho");
    await mine(page, "Hello").getByText("Sent", { exact: true }).waitFor();
    await sendsOnlyOnce(mac);
  },

  "a sign-out clears the draft and the message": async (page, mac) => {
    await say(page, "Hello");
    await page.getByText("Sent", { exact: true }).waitFor();
    await field(page).fill("Half a tho");
    await page.goto(`${mac.url}/safety`);
    await page.getByRole("button", { name: "Sign out" }).waitFor();
    mac.now.signedIn = false;
    await page.getByRole("button", { name: "Sign out" }).tap();
    await page.getByRole("button", { name: "Sign in" }).waitFor();
    assert.equal(await page.evaluate(() => localStorage.length), 0);
    mac.now.signedIn = true;
    await page.goto(mac.url);
    await openChat(page);
    assert.equal(await field(page).inputValue(), "");
    assert.equal(await page.locator(".chat-sent").count(), 0);
  },

  "two open tabs lose no message and double none": async (page, mac) => {
    const { rows, sends } = mac.chat.inbox;
    const other = await page.context().newPage();
    await other.goto(mac.url);
    await openChat(other);
    await say(other, "Hello");
    await other.getByText("Sent", { exact: true }).waitFor();
    // The Mac of this test knows the newest stream only, so the first tab waits with its message.
    await say(page, "Again");
    await field(page).fill("Half a tho");
    await other.reload();
    await openChat(other);
    // The browser brings the words of one tab to the other with a delay.
    await other.waitForFunction(() => document.querySelector("textarea")?.value === "Half a tho");

    for (const text of ["Hello", "Again"]) {
      // oxlint-disable-next-line no-await-in-loop
      await mine(other, text).getByText("Sent", { exact: true }).waitFor();
    }

    await mine(page, "Again").getByText("Sent", { exact: true }).waitFor();
    assert.equal(await page.locator(".chat-sent").count(), 2);
    assert.equal(rows.size, 2);
    assert.equal(new Set(sends.map(({ id }) => id)).size, 2);
  },

  "two open tabs that send one draft make one message": async (page, mac) => {
    await field(page).fill("Hello");
    const other = await page.context().newPage();
    await other.goto(mac.url);
    await openChat(other);
    assert.equal(await field(other).inputValue(), "Hello");
    await Promise.all([page, other].map(submit));
    await mine(other, "Hello").getByText("Sent", { exact: true }).waitFor();
    await mine(page, "Hello").getByText("Sent", { exact: true }).waitFor();
    assert.equal(await page.locator(".chat-sent").count(), 1);
    assert.equal(await field(page).inputValue(), "");
    await sendsOnlyOnce(mac);
  },

  "an order that the Mac forgot waits for the owner": async (page, mac) => {
    await say(page, "Hello");
    await page.getByText("Sent", { exact: true }).waitFor();
    await page.goto("about:blank");
    mac.chat.inbox.rows.clear();
    await page.goto(mac.url);
    await openChat(page);
    await page.getByText("The Mac does not know this").waitFor();
    assert.equal(mac.chat.inbox.sends.length, 1);
    await again(page).tap();
    await page.getByText("Sent", { exact: true }).waitFor();
    assert.equal(mac.chat.inbox.sends.length, 2);
  },

  "a lost reply and a busy Mac never end in Not sent": async (page, mac) => {
    mac.chat.inbox.next.push("lost", 429, 429, 429);
    await say(page, "Hello");
    const end = page.getByText("Sent", { exact: true }).or(page.getByText("Not sent"));
    await end.waitFor({ timeout: 15_000 });
    assert.equal(await end.textContent(), "Sent");
    // A browser repeats a cut request by itself.
    await sendsOnlyOnce(mac);
  },

  "a busy answer for one agent holds up no other agent": async (page, mac) => {
    const { promise, resolve } = Promise.withResolvers<void>();
    const { inbox } = mac.chat;
    inbox.hold = promise;
    inbox.next.push(503);
    await say(page, "To one");
    await page.getByText("Sending…").waitFor();
    await page.locator(".kit-push-open .kit-push-back").tap();
    await page.locator(".kit-row button", { hasText: "Harbor" }).first().tap();
    await named(page, "Harbor");
    await page.getByText("Checking the landscape layout…").waitFor();
    await say(page, "To two");
    await mine(page, "To two").getByText("Sent", { exact: true }).waitFor();
    resolve();
  },

  "a Mac that takes no messages gives the words back and ends no agent": async (page, mac) => {
    mac.chat.inbox.hasRoutes = false;
    await say(page, "Hello");
    await page.getByText("This Mac cannot take messages yet").waitFor();
    assert.equal(await field(page).inputValue(), "Hello");
  },

  "a full storage says so, and the draft stays over the lock screen": async (page, mac) => {
    await page.evaluate(() => {
      Storage.prototype.setItem = () => {
        throw new DOMException("full", "QuotaExceededError");
      };
    });
    await field(page).fill("Half a tho");
    await page.getByText("This device cannot store your words").waitFor();
    mac.now.signedIn = false;
    await visitAgain(page);
    await page.getByRole("button", { name: "Sign in" }).waitFor();
    mac.now.signedIn = true;
    await visitAgain(page);
    await enterChat(page);
    assert.equal(await field(page).inputValue(), "Half a tho");
  },

  "a draft that a full storage did not take pushes out no message of another tab": async (
    page,
    mac,
  ) => {
    await fillStorage(page);
    await field(page).fill("x".repeat(3_500));
    await page.getByText("This device cannot store your words").waitFor();
    const other = await page.context().newPage();
    await other.goto(mac.url);
    await openChat(other);
    await say(other, "Hello");
    await mine(other, "Hello").waitFor();
    await field(page).fill("Short");
    await mine(other, "Hello").getByText("Sent", { exact: true }).waitFor();
    assert.equal(await field(page).inputValue(), "Short");
    await sendsOnlyOnce(mac);
  },

  "a sign-out in another tab clears a draft that was never stored": async (page, mac) => {
    await fillStorage(page);
    await field(page).fill("x".repeat(3_500));
    await page.getByText("This device cannot store your words").waitFor();
    assert.deepEqual(await page.evaluate(() => Object.keys(localStorage)), ["pad"]);
    const other = await page.context().newPage();
    await other.goto(`${mac.url}/safety`);
    await other.getByRole("button", { name: "Sign out" }).waitFor();
    mac.now.signedIn = false;
    await other.getByRole("button", { name: "Sign out" }).tap();
    await other.getByRole("button", { name: "Sign in" }).waitFor();
    await visitAgain(page);
    await page.getByRole("button", { name: "Sign in" }).waitFor();
    mac.now.signedIn = true;
    await visitAgain(page);
    await enterChat(page);
    assert.equal(await field(page).inputValue(), "");
  },

  "a sign-out in another tab stops a message that waits for the lock": async (page, mac) => {
    const free = await holdLock(page);
    await field(page).fill("Old");
    await submit(page);
    await field(page).fill("New");
    const other = await page.context().newPage();
    await other.goto(`${mac.url}/safety`);
    await other.getByRole("button", { name: "Sign out" }).waitFor();
    mac.now.signedIn = false;
    await other.getByRole("button", { name: "Sign out" }).tap();
    await other.getByRole("button", { name: "Sign in" }).waitFor();
    await visitAgain(page);
    await page.getByRole("button", { name: "Sign in" }).waitFor();
    await free();
    assert.equal(await page.evaluate(() => localStorage.length), 0);
    mac.now.signedIn = true;
    await visitAgain(page);
    await enterChat(page);
    assert.equal(await field(page).inputValue(), "");
    assert.equal(await page.locator(".chat-sent").count(), 0);
    assert.equal(mac.chat.inbox.sends.length, 0);
  },

  "a second message stays in the box while the first one waits for the lock": async (page, mac) => {
    const free = await holdLock(page);
    await field(page).fill("One");
    await submit(page);
    await field(page).fill("Two");
    await submit(page);
    assert.equal(await field(page).inputValue(), "Two");
    await free();
    await mine(page, "One").getByText("Sent", { exact: true }).waitFor();
    assert.equal(await field(page).inputValue(), "Two");
    await send(page).tap();
    await mine(page, "Two").getByText("Sent", { exact: true }).waitFor();
    assert.deepEqual(
      mac.chat.inbox.sends.map(({ text }) => text),
      ["One", "Two"],
    );
  },

  "a Mac without the routes and a cut question leave the choice to the owner": async (
    page,
    mac,
  ) => {
    mac.chat.inbox.hasRoutes = false;
    let sends = 0;
    page.on("request", (request) => {
      sends += Number(request.url().endsWith("/api/chat/send"));
    });
    await page.route("**/api/chat/sent", (route) => route.abort(), { times: 1 });
    await say(page, "Hello");
    await page.waitForFunction(
      () => JSON.parse(localStorage.getItem("orch-messages") ?? "{}").messages?.[0]?.next > 0,
    );
    await page.reload();
    await openChat(page);
    await mine(page, "Hello").getByText("The Mac does not know this").waitFor();
    assert.ok(await again(page).isVisible());
    assert.equal(sends, 1);
    await say(page, "More");
    await page.getByText("This Mac cannot take messages yet").waitFor();
    assert.equal(await field(page).inputValue(), "More");
  },

  "a line stands for the box while the agent gets no messages, and the chat stays": async (
    page,
    mac,
  ) => {
    await field(page).fill("Half a tho");
    await atEnd(page);
    await swap(page, mac, false);
    await page.getByRole("status").getByText(CANNOT_SEND).waitFor();
    await atEnd(page);
    assert.equal(await page.locator(".chat-say-box").isVisible(), false);
    await swap(page, mac, true);
    assert.equal(await field(page).inputValue(), "Half a tho");
  },

  "no item moves when a line stands for a high box at the end": async (page, mac) => {
    for (const words of ["One\nTwo\nThree", "Many words in one long line. ".repeat(4)]) {
      // oxlint-disable-next-line no-await-in-loop
      await field(page).fill(words);
      // oxlint-disable-next-line no-await-in-loop
      await atEnd(page);
      // oxlint-disable-next-line no-await-in-loop
      await swap(page, mac, false);
      // oxlint-disable-next-line no-await-in-loop
      await atEnd(page);
      // oxlint-disable-next-line no-await-in-loop
      await swap(page, mac, true);
      // oxlint-disable-next-line no-await-in-loop
      assert.equal(await field(page).inputValue(), words);
    }
  },

  "words that are still composed stay when the field goes away": async (page, mac) => {
    await field(page).fill("Half a ");
    await field(page).evaluate((area) => {
      area.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
      (area as HTMLTextAreaElement).value = "Half a thought";
      area.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing: true }));
    });
    await swap(page, mac, false);
    await swap(page, mac, true);
    assert.equal(await field(page).inputValue(), "Half a thought");
  },

  "a new yes of the Mac takes the refusal away": async (page, mac) => {
    mac.chat.canSend = true;
    mac.chat.send();
    mac.chat.inbox.next.push(424);
    await say(page, "Hello");
    const line = page.getByRole("status").getByText(CANNOT_SEND);
    await line.waitFor();
    mac.chat.send();
    await line.waitFor({ state: "detached", timeout: 5_000 });
    assert.equal(await field(page).inputValue(), "Hello");
  },

  "a reader keeps the place when a line stands for a high box": async (page, mac) => {
    await field(page).fill("One\nTwo\nThree");
    await atEnd(page);
    await scrollBack(page);
    await swap(page, mac, false);
    await assertGap(page, ".chat-say-notice");
    const line = await boxOf(page, ".chat-say-notice");
    await assertSolid(page, line);
    await swap(page, mac, true);
    await assertGap(page, ".chat-say-box");
    assert.equal(await field(page).inputValue(), "One\nTwo\nThree");
  },

  "the line ends the typing, and the tabs come back": async (page, mac) => {
    await field(page).focus();
    await openKeyboard(page);
    await page.locator(".kit-tabs").waitFor({ state: "hidden" });
    mac.chat.canSend = false;
    mac.chat.send();
    await page.locator(".kit-tabs").waitFor();
  },

  "a refused message comes back with the calm line": async (page, mac) => {
    mac.chat.inbox.next.push(424);
    await say(page, "Hello");
    const line = page.getByRole("status").getByText(CANNOT_SEND);
    await line.waitFor();
    assert.equal(await field(page).inputValue(), "Hello");
    const colorOf = (selector: string) =>
      page.locator(selector).evaluate((one) => getComputedStyle(one).color);
    assert.equal(await colorOf(".chat-say-notice"), await colorOf(".chat-now-line"));
    mac.chat.canSend = false;
    mac.chat.send();
    await field(page).waitFor({ state: "detached" });
    assert.equal(await line.count(), 1);
    mac.chat.canSend = true;
    mac.chat.send();
    await field(page).waitFor();
    assert.equal(await field(page).inputValue(), "Hello");
    assert.equal(await line.count(), 0);
  },

  "very big text leaves the line whole above the tabs": async (page, mac) => {
    await page.evaluate(() => (document.documentElement.style.fontSize = "310%"));
    await settled(page);
    mac.chat.canSend = false;
    mac.chat.send();
    await field(page).waitFor({ state: "detached" });
    await atEnd(page);
    const line = await boxOf(page, ".chat-say-notice");
    assert.ok(line.x >= 0 && line.right <= PHONE.width);
    assert.ok(line.bottom <= (await boxOf(page, ".kit-tabs")).y + 1);
    await scrollBack(page);
    await assertGap(page, ".kit-tabs");
  },

  "a late 401 to a message leaves the next session alone": async (page, mac) => {
    const held = Promise.withResolvers<void>();
    const asked = Promise.withResolvers<void>();
    await page.route(
      "**/api/chat/send",
      async (route) => {
        asked.resolve();
        await held.promise;
        await route.fulfill({ status: 401 });
      },
      { times: 1 },
    );
    await say(page, "Hello");
    await asked.promise;
    await page.route("**/api/session", (route) =>
      route.fulfill({ json: { signed_in: true, csrf: "t2", seconds_left: 300, device: "other" } }),
    );
    const switched = page.waitForRequest("**/api/stream");
    await visitAgain(page);
    await switched;
    await enterChat(page);
    const answered = page.waitForResponse("**/api/chat/send");
    held.resolve();
    await answered;
    await mine(page, "Hello").getByText("Sent", { exact: true }).waitFor({ timeout: 15_000 });
    await sendsOnlyOnce(mac);
  },

  "the keyboard hides the tabs, and the box stands on it": async (page) => {
    await field(page).focus();
    await openKeyboard(page);
    await page.locator(".kit-tabs").waitFor({ state: "hidden" });
    const box = await boxOf(page, ".chat-say-box");
    const edge = PHONE.height - KEYBOARD_PX;
    assert.ok(box.bottom <= edge && box.bottom > edge - 24, `${box.bottom}`);
    await openKeyboard(page, 0);
    await page.locator(".kit-tabs").waitFor();
  },

  "a reader keeps the place while the box grows and the keyboard opens": async (page) => {
    await page.locator(PAGE).evaluate((box) => box.scrollTo(0, 120));
    await jump(page).waitFor();
    const top = () =>
      page.locator("[data-item]").evaluateAll((all) => all[3]?.getBoundingClientRect().top ?? NaN);
    const start = await top();
    await field(page).evaluate((area) => (area as HTMLElement).focus({ preventScroll: true }));
    await openKeyboard(page);
    assert.ok(Math.abs((await top()) - start) <= 1.5, "keyboard");
    await page.keyboard.type("One");
    await page.keyboard.press("Enter");
    await page.keyboard.type("Two");
    assert.ok(Math.abs((await top()) - start) <= 1.5, `box ${(await top()) - start}`);
  },

  "the jump button stands just above the box and moves with it": async (page) => {
    await scrollBack(page);
    await assertGap(page, ".chat-say-box");
    await field(page).fill("One\nTwo\nThree");
    await assertGap(page, ".chat-say-box");
    await field(page).focus();
    await openKeyboard(page);
    await page.locator(".kit-tabs").waitFor({ state: "hidden" });
    await assertGap(page, ".chat-say-box");
  },

  "no chat text shines through the box, the jump button or the gap above the tabs": async (
    page,
  ) => {
    await scrollBack(page);
    const box = await boxOf(page, ".chat-say-box");
    const tabs = await boxOf(page, ".kit-tabs");
    const { x, y, width, height } = box;
    await assertSolid(page, { x: x + 28, y: y + 2, width: width - 56, height: height - 4 });
    await assertSolid(page, {
      x: 0,
      y: box.bottom,
      width: PHONE.width,
      height: tabs.y - box.bottom,
    });
    await assertSolid(page, await middleOfJump(page));
  },

  "the jump button stands just above the tabs when the box does not float": async (page) => {
    await page.evaluate(() => (document.documentElement.style.fontSize = "310%"));
    await settled(page);
    await scrollBack(page);
    await assertGap(page, ".kit-tabs");
    const arrow = await boxOf(page, ".chat-jump svg");
    const key = await boxOf(page, ".chat-jump button");
    assert.ok(arrow.x > key.x && arrow.right < key.right && arrow.bottom < key.bottom, "arrow");
    await assertSolid(page, await middleOfJump(page));
  },

  "very big text leaves field and Send in reach": async (page) => {
    await page.evaluate(() => (document.documentElement.style.fontSize = "310%"));
    await settled(page);
    await field(page).fill("Hello");
    const box = await boxOf(page, ".chat-say-box");
    const key = await boxOf(page, ".chat-say-send");
    assert.ok(box.x >= 0 && box.right <= PHONE.width && key.right <= box.right + 1);
    assert.ok((await boxOf(page, "textarea")).width > 60);
    await send(page).tap();
    await page.getByText("Sent", { exact: true }).waitFor();
  },
};

/** Puts the line or the box in the place of the other. No item of the chat moves. */
async function swap(page: Page, mac: Mac, canSend: boolean) {
  const places = () =>
    page
      .locator("[data-item]")
      .evaluateAll((all) => all.map((one) => one.getBoundingClientRect().top));
  const start = await places();
  mac.chat.canSend = canSend;
  mac.chat.send();
  await field(page).waitFor({ state: canSend ? "visible" : "detached" });
  const end = await places();
  assert.ok(
    start.every((top, at) => Math.abs(top - (end[at] ?? NaN)) <= 1),
    `${start.join()} ${end.join()}`,
  );
}

async function scrollBack(page: Page) {
  await page.locator(PAGE).evaluate((box) => box.scrollTo(0, 120));
  await jump(page).waitFor();
}

/** The square inside the round button. */
async function middleOfJump(page: Page) {
  const key = await jump(page).boundingBox();
  assert.ok(key, "jump");
  const edge = key.width * 0.2;

  return {
    x: key.x + edge,
    y: key.y + edge,
    width: key.width - 2 * edge,
    height: key.height - 2 * edge,
  };
}

/** A part of the screen looks the same with and without the chat text behind it. */
async function assertSolid(page: Page, clip: Clip) {
  const texts = page.locator(".chat > :not(.chat-foot)");
  const show = (visibility: string) =>
    texts.evaluateAll((all, value) => {
      for (const one of all as HTMLElement[]) {
        one.style.visibility = value;
      }
    }, visibility);
  const look = () => page.screenshot({ clip });
  const withText = await look();
  await show("hidden");
  const without = await look();
  await show("");
  assert.ok(withText.equals(without), `text shines through at ${clip.y}`);
}

/** The gap between the jump button and the part below it. */
async function assertGap(page: Page, below: string) {
  const key = await jump(page).boundingBox();
  assert.ok(key, "jump");
  const gap = (await boxOf(page, below)).y - key.y - key.height;
  assert.ok(gap >= 8 && gap <= 12, `${gap} above ${below}`);
}

async function staysAtTheRight(page: Page) {
  const about = () => boxOf(page, ".kit-detail-end button");

  for (const top of [0, 200]) {
    // oxlint-disable-next-line no-await-in-loop
    await page.locator(PAGE).evaluate((box, y) => box.scrollTo(0, y), top);
    // oxlint-disable-next-line no-await-in-loop
    const { x, y, right } = await about();
    assert.ok(right <= SHAPES.wide.width && right > SHAPES.wide.width - 40, `${right}`);
    assert.ok(y >= 0 && y < 60, `${y}`);
    // oxlint-disable-next-line no-await-in-loop
    const text = await page
      .locator(".kit-detail-head h2")
      .evaluate(
        (title) =>
          title.getBoundingClientRect().right - parseFloat(getComputedStyle(title).paddingRight),
      );
    assert.ok(text <= x, `title ${text} ${x}`);
  }
}

async function grows(page: Page, shape: string, size: typeof PHONE) {
  const start = await boxOf(page, ".chat-say-box");
  assert.ok(start.x >= 0 && start.right <= size.width && start.bottom <= size.height);

  if (shape !== "wide") {
    const gap = (await boxOf(page, ".kit-tabs")).y - start.bottom;
    assert.ok(gap >= -1 && gap < 16, `gap ${gap}`);
  }

  assert.ok((await boxOf(page, ".chat-now")).bottom <= start.y + 1, "the state is covered");
  await field(page).fill("One\nTwo\nThree");
  const grown = await boxOf(page, ".chat-say-box");
  assert.ok(grown.height > start.height + 20, `${grown.height}`);
  assert.ok(Math.abs(grown.bottom - start.bottom) <= 1);
  await atEnd(page);
  await field(page).fill("Line\n".repeat(60));
  assert.ok((await boxOf(page, ".chat-say-box")).height < size.height / 2);
}

for (const look of ["ios", "android"] as const) {
  describe(look, { concurrency: 3 }, () => {
    let browser: Browser;
    before(async () => void (browser = await LOOKS[look].engine.launch()));
    after(() => browser.close());

    const on = (setting: Partial<Setting>, visit: (page: Page, mac: Mac) => Promise<void>) =>
      onPhone(
        browser,
        { look, colorScheme: "dark", signedIn: true, ...PHONE, ...setting },
        async (page, mac) => {
          await openChat(page);
          await visit(page, mac);
        },
      );

    for (const [name, visit] of Object.entries(CASES)) {
      test(name, async () => {
        const faults = await on({}, visit);
        assert.ok(LOUD.has(name) || faults.length === 0, faults.join());
      });
    }

    for (const [shape, size] of Object.entries(SHAPES)) {
      test(`the box stands free and grows, ${shape}`, async () =>
        assert.deepEqual(await on(size, (page) => grows(page, shape, size)), []));
    }

    test("the button About this agent stays at the right of the title, wide", async () =>
      assert.deepEqual(await on(SHAPES.wide, staysAtTheRight), []));
  });
}
