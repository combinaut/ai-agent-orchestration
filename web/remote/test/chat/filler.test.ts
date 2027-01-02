import { Filler } from "#app/chat/Filler.ts";
import { Chat } from "#app/live/Chat.ts";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

function reading() {
  const page = document.createElement("div");
  const stop = new AbortController();
  const chat = new Chat({
    post: () => Promise.reject(new Error("unused")),
    lock: () => undefined,
    isConfirmed: () => true,
  });
  chat.place = { isFollowing: false };
  const filler = new Filler({ chat, page, near: () => undefined, signal: stop.signal });
  let isStill = false;

  return {
    chat,
    stop,
    ask: () => void filler.still().then(() => (isStill = true)),
    scroll: () => page.dispatchEvent(new Event("scroll")),
    touch: (type: string, count: number) =>
      page.dispatchEvent(
        Object.assign(new Event(type), { touches: Array.from({ length: count }, () => ({})) }),
      ),
    async isStillAfter(ms: number) {
      await vi.advanceTimersByTimeAsync(ms);

      return isStill;
    },
  };
}

test("a page is still 120 ms after its last movement", async () => {
  const page = reading();
  page.scroll();
  page.ask();
  assert.equal(await page.isStillAfter(100), false);
  page.scroll();
  assert.equal(await page.isStillAfter(100), false);
  assert.equal(await page.isStillAfter(30), true);
});

test("a finger on the page holds it until it lifts", async () => {
  const page = reading();
  page.touch("touchstart", 1);
  page.ask();
  assert.equal(await page.isStillAfter(2_000), false);
  page.touch("touchend", 0);
  assert.equal(await page.isStillAfter(200), true);
});

test("the end and a page that is taken down do not wait", async () => {
  const end = reading();
  end.chat.place = { isFollowing: true };
  end.scroll();
  end.ask();
  assert.equal(await end.isStillAfter(0), true);

  const closed = reading();
  closed.touch("touchstart", 1);
  closed.stop.abort();
  closed.ask();
  assert.equal(await closed.isStillAfter(0), true);
});
