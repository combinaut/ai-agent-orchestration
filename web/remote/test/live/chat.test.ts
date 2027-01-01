import { Chat } from "#app/live/Chat.ts";
import type { ChatEvent } from "#app/types/ChatEvent.ts";
import { eventOf, item, pageOf } from "#test/chat/sample.ts";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);

function open(answers: (number | ChatEvent)[] = []) {
  const sent: [string, unknown][] = [];
  const lock = vi.fn<() => void>();
  const chat = new Chat({
    lock,
    post(path, body) {
      sent.push([path, body]);
      const answer = answers.shift() ?? 204;

      return Promise.resolve(
        typeof answer === "number"
          ? new Response(null, { status: answer })
          : new Response(JSON.stringify(answer)),
      );
    },
  });

  return { chat, sent, lock, send: (event: ChatEvent) => chat.receive(JSON.stringify(event)) };
}

const page = (...names: string[]) =>
  pageOf(
    names.map((name) => item(name)),
    { before: "p0" },
  );
const ids = (chat: Chat) => chat.talk.value?.items.map(({ id }) => id).join(" ");

test("an agent is asked for once there is a lease, and its page is live", async () => {
  const { chat, sent, send } = open();
  chat.watch("work-1");
  assert.deepEqual(sent, []);

  chat.lease("lease-1");
  assert.deepEqual(sent, [["/api/chat", { lease: "lease-1", epoch: 1, agent: "work-1" }]]);
  assert.equal(chat.isLive.value, false);
  send(eventOf(page("a")));
  assert.equal(chat.isLive.value, true);
  assert.equal(chat.status.value, "Testing…");
  assert.equal(ids(chat), "a");
});

test("only an event of this lease, epoch and agent counts", () => {
  const { chat, send } = open();
  chat.lease("lease-1");
  chat.watch("work-1");

  for (const other of [{ lease: "x" }, { epoch: 2 }, { agent: "work-2" }]) {
    send(eventOf(page("a"), other));
  }

  chat.receive("{");
  chat.receive(JSON.stringify(eventOf({ ...page("a"), items: [{ id: 1 }] } as never)));
  assert.equal(chat.talk.value, undefined);
});

test("another agent starts empty, a return to the same one keeps its words", () => {
  const { chat, sent, send } = open();
  chat.lease("lease-1");
  chat.watch("work-1");
  send(eventOf(page("a")));
  chat.rest();
  assert.deepEqual(sent.at(-1)?.[1], { lease: "lease-1", epoch: 2, agent: null });
  assert.equal(chat.isLive.value, false);

  chat.watch("work-1");
  assert.equal(ids(chat), "a");
  chat.watch("work-2");
  assert.equal(ids(chat), undefined);
  assert.deepEqual(sent.at(-1)?.[1], { lease: "lease-1", epoch: 4, agent: "work-2" });
});

test("a refused agent is asked for again and then offers a try", async () => {
  const { chat, sent } = open([429, 409, 503, 503]);
  chat.lease("lease-1");
  chat.watch("work-1");
  await wait(1_500 + 3_000 + 6_000);
  assert.equal(sent.length, 4);
  assert.equal(chat.trouble.value?.isOver, true);
  await wait(60_000);
  assert.equal(sent.length, 4);

  chat.again();
  assert.equal(sent.length, 5);
  assert.equal(chat.trouble.value, undefined);
});

test("a session that is over locks the page", async () => {
  const { chat, lock } = open([401]);
  chat.lease("lease-1");
  chat.watch("work-1");
  await wait(0);
  assert.equal(lock.mock.calls.length, 1);
});

test("earlier steps come once per call and a refusal leaves the button", async () => {
  const { chat, sent, send } = open([
    204,
    429,
    eventOf(pageOf([item("x"), item("a")], { before: null })),
  ]);
  chat.lease("lease-1");
  chat.watch("work-1");
  send(eventOf(page("a")));

  const first = chat.loadEarlier();
  void chat.loadEarlier();
  await first;
  assert.equal(sent.length, 2);
  assert.deepEqual(sent[1], ["/api/chat/earlier", { lease: "lease-1", epoch: 1, before: "p0" }]);
  assert.equal(chat.earlier.value, "failed");

  await chat.loadEarlier();
  assert.equal(ids(chat), "x a");
  assert.equal(chat.talk.value?.before, null);
  assert.equal(chat.earlier.value, "idle");
});

test("going to now drops what a reader held", () => {
  const { chat, send } = open();
  chat.lease("lease-1");
  chat.watch("work-1");
  send(eventOf(page("a")));
  chat.place.isFollowing = false;
  send(eventOf(page("y", "z")));
  assert.equal(ids(chat), "a");

  chat.goToNow();
  assert.equal(ids(chat), "y z");
  assert.equal(chat.place.isFollowing, true);
});

test("clearing leaves nothing and asks for nothing", () => {
  const { chat, sent, send } = open();
  chat.lease("lease-1");
  chat.watch("work-1");
  send(eventOf(page("a")));
  chat.clear();
  send(eventOf(page("b")));
  assert.equal(chat.talk.value, undefined);
  assert.equal(chat.status.value, "");
  assert.equal(sent.length, 1);
});
