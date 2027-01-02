import { CANNOT_SEND } from "#app/chat/outbox.ts";
import { Chat } from "#app/live/Chat.ts";
import type { ChatEvent } from "#app/types/ChatEvent.ts";
import { eventOf, item, pageOf } from "#test/chat/sample.ts";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const reader = { near: () => undefined, still: () => Promise.resolve() };
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);

function open(answers: (number | ChatEvent)[] = []) {
  const sent: [string, unknown][] = [];
  const chat = new Chat({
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

  return { chat, sent, send: (event: ChatEvent) => chat.receive(JSON.stringify(event)) };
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
  chat.receive(JSON.stringify(eventOf(page("a"), { can_send: "no" } as never)));
  chat.receive(JSON.stringify(eventOf({ ...page("a"), items: [{ id: 1 }] } as never)));
  assert.equal(chat.talk.value, undefined);
});

test("the newest event says whether the agent gets messages", async () => {
  const { chat, send } = open();
  chat.lease("lease-1");
  chat.watch("work-1", "seat");
  const told = [undefined, false, true, undefined].map((can_send) => {
    send(eventOf(page("a"), can_send === undefined ? {} : { can_send }));

    return chat.canSend.value;
  });
  assert.deepEqual(told, [undefined, false, true, undefined]);

  send(eventOf(page("a"), { can_send: false }));
  chat.unlease();
  assert.equal(chat.canSend.value, false);
  chat.watch("work-2");
  assert.equal(chat.canSend.value, undefined);
});

test("only a yes of the Mac takes the refusal away", async () => {
  const { chat, send } = open([204, 424]);
  const notice = () => chat.outbox.notices.value["seat"];
  chat.lease("lease-1");
  chat.watch("work-1", "seat");
  send(eventOf(page("a"), { can_send: false }));
  chat.outbox.resume("seat");
  await wait(0);
  chat.outbox.write("seat", "Hello");
  await chat.outbox.send("seat");
  await wait(0);
  assert.equal(notice(), CANNOT_SEND);
  assert.equal(chat.outbox.draftOf("seat"), "Hello");
  send(eventOf(page("a")));
  assert.equal(notice(), CANNOT_SEND);
  send(eventOf(page("a"), { can_send: true }));
  assert.equal(notice(), undefined);
  assert.equal(chat.outbox.draftOf("seat"), "Hello");
  chat.outbox.notices.value["seat"] = CANNOT_SEND;
  send(eventOf(page("a"), { can_send: true }));
  assert.equal(notice(), CANNOT_SEND);
  chat.outbox.notices.value["seat"] = "Too long";
  send(eventOf(page("a")));
  send(eventOf(page("a"), { can_send: true }));
  assert.equal(notice(), "Too long");
  chat.outbox.pause();
});

test("another agent starts empty, a return to the same one keeps its words", async () => {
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
  await wait(1_100);
  assert.deepEqual(sent.at(-1)?.[1], { lease: "lease-1", epoch: 3, agent: "work-2" });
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

test("earlier steps come once per call and a refusal waits for a tap", async () => {
  const { chat, sent, send } = open([
    204,
    503,
    eventOf(pageOf([item("x"), item("a")], { before: null })),
  ]);
  chat.lease("lease-1");
  chat.watch("work-1");
  send(eventOf(page("a")));

  const first = chat.loadEarlier(reader);
  void chat.loadEarlier(reader);
  await first;
  assert.equal(sent.length, 2);
  assert.deepEqual(sent[1], ["/api/chat/earlier", { lease: "lease-1", epoch: 1, before: "p0" }]);
  assert.equal(chat.earlier.value, "failed");

  await chat.loadEarlier(reader);
  assert.equal(sent.length, 2);
  chat.retryEarlier();
  await chat.loadEarlier(reader);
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

const isOver = (chat: Chat) => chat.trouble.value?.isOver;

const watching = (answers?: (number | ChatEvent)[]) => {
  const all = open(answers);
  all.chat.lease("lease-1");
  all.chat.watch("work-1");

  return all;
};

test("two fast taps ask for the second agent one second later, once", async () => {
  const { chat, sent, send } = watching();
  chat.watch("work-2");
  chat.watch("work-3");
  send(eventOf(page("a")));
  assert.equal(chat.talk.value, undefined);
  assert.equal(sent.length, 1);

  await wait(1_100);
  assert.equal(sent.length, 2);
  assert.deepEqual(sent[1]?.[1], { lease: "lease-1", epoch: 2, agent: "work-3" });
  send(eventOf(page("b"), { epoch: 2, agent: "work-3" }));
  assert.equal(ids(chat), "b");
});

test("a new lease is asked at once from epoch 1", () => {
  const { chat, sent } = watching();
  chat.unlease();
  chat.lease("lease-2");
  assert.deepEqual(sent.at(-1)?.[1], { lease: "lease-2", epoch: 1, agent: "work-1" });
});

test("a short change of streams keeps the live words, a longer one marks them as old", async () => {
  const { chat, send } = watching();
  send(eventOf(page("a")));
  chat.unlease();
  assert.equal(chat.isNow.value, true);
  chat.lease("lease-2");
  send(eventOf(page("a", "b"), { lease: "lease-2" }));
  await wait(2_000);
  assert.equal(chat.isNow.value, true);

  chat.unlease();
  await wait(1_000);
  assert.equal(chat.isNow.value, false);
  assert.equal(chat.isOld.value, true);
  assert.equal(ids(chat), "a b");

  chat.lease("lease-3");
  assert.equal(chat.isOld.value, true);
  send(eventOf(page("b"), { lease: "lease-3" }));
  assert.equal(chat.isNow.value, true);
  assert.equal(chat.isOld.value, false);
});

test("nothing is now after a return from the background until a new page is there", async () => {
  const { chat, send } = watching();
  send(eventOf(page("a")));
  chat.leave();
  assert.equal(chat.isNow.value, false);
  await wait(60_000);
  assert.equal(chat.isOld.value, false);

  chat.lease("lease-2");
  assert.equal(chat.isNow.value, false);
  await wait(1_000);
  assert.equal(chat.isOld.value, true);
  send(eventOf(page("b"), { lease: "lease-2" }));
  assert.equal(chat.isNow.value, true);
});

test("a page that never comes is asked for again and then offers a try", async () => {
  const { chat, sent } = watching();
  await wait(7_900);
  assert.equal(isOver(chat), undefined);
  await wait(200);
  assert.equal(isOver(chat), false);
  await wait(60_000);
  assert.equal(sent.length, 4);
  assert.equal(isOver(chat), true);
});

test("a damaged event marks the words as old and asks again, three times at most", async () => {
  const { chat, sent, send } = watching();
  send(eventOf(page("a")));
  chat.receive("{");
  chat.receive("{");
  assert.equal(chat.isNow.value, false);
  assert.equal(chat.isOld.value, true);
  assert.equal(ids(chat), "a");
  assert.match(chat.trouble.value?.text ?? "", /cannot be read/);
  assert.equal(sent.length, 1);

  for (const ms of [1_500, 3_000, 6_000]) {
    // oxlint-disable-next-line no-await-in-loop
    await wait(ms);
    chat.receive("{");
  }

  assert.equal(sent.length, 4);
  assert.equal(chat.trouble.value?.isOver, true);
  await wait(60_000);
  chat.receive("{");
  assert.equal(sent.length, 4);
});

test("a good page after a damaged one is live again", async () => {
  const { chat, send } = watching();
  chat.receive("{");
  await wait(1_500);
  send(eventOf(page("a"), { epoch: 2 }));
  assert.equal(chat.trouble.value, undefined);
  assert.equal(chat.isNow.value, true);
  await wait(60_000);
  assert.equal(chat.isNow.value, true);
});

test("a damaged event of a closed conversation changes nothing", () => {
  const { chat, sent } = watching();
  chat.rest();
  chat.receive("{");
  assert.equal(chat.trouble.value, undefined);
  assert.equal(sent.length, 2);
});

test("earlier steps wait for a busy Mac, two times at most", async () => {
  const older = eventOf(pageOf([item("x")], { before: "p9" }));
  const { chat, sent, send } = watching([204, 429, older, 429, 429, 429]);
  send(eventOf(page("a")));
  void chat.loadEarlier(reader);
  await wait(0);
  assert.equal(chat.earlier.value, "loading");
  await wait(1_100);
  assert.equal(ids(chat), "x a");

  void chat.loadEarlier(reader);
  await wait(10_000);
  assert.equal(sent.length, 6);
  assert.equal(chat.earlier.value, "failed");
});

test("earlier steps that a new stream overtook are dropped", async () => {
  const { chat, sent, send } = watching([204, 429]);
  send(eventOf(page("a")));
  void chat.loadEarlier(reader);
  await wait(0);
  chat.lease("lease-2");
  await wait(5_000);
  assert.equal(sent.length, 3);
  assert.equal(ids(chat), "a");
  assert.equal(chat.earlier.value, "idle");
});

test("a page that is here outlives a lost answer", async () => {
  const { chat, send } = watching([503]);
  send(eventOf(page("a")));
  await wait(60_000);
  assert.equal(chat.trouble.value, undefined);
  assert.equal(chat.isNow.value, true);
});

test("the row that took over is the next choice, and its words go on", async () => {
  const { chat, sent, send } = open();
  chat.lease("lease-1");
  chat.watch("work-1");
  send(eventOf(page("a")));
  send(eventOf(page("a", "b"), { row: "work-9" }));
  assert.equal(chat.row.value, "work-9");

  chat.watch("work-9");
  await wait(2_000);
  assert.equal(sent.length, 1);
  chat.unlease();
  chat.lease("lease-2");
  assert.deepEqual(sent.at(-1), ["/api/chat", { lease: "lease-2", epoch: 1, agent: "work-9" }]);
  assert.equal(ids(chat), "a b");

  send(eventOf(page("a", "c"), { lease: "lease-2", agent: "work-9", row: "work-9" }));
  assert.equal(chat.isLive.value, true);
});

test("an agent without a row is asked for by its last one", () => {
  const { chat, sent, send } = open();
  chat.lease("lease-1");
  chat.watch("work-1");
  send(eventOf(page("a"), { row: "work-9" }));
  send(eventOf(page("a"), { row: null }));
  assert.equal(chat.row.value, null);

  chat.lease("lease-2");
  assert.deepEqual(sent.at(-1), ["/api/chat", { lease: "lease-2", epoch: 1, agent: "work-9" }]);
});

test("another agent forgets the row of the one before", () => {
  const { chat, send } = open();
  chat.lease("lease-1");
  chat.watch("work-1");
  send(eventOf(page("a"), { row: "work-9" }));
  chat.watch("work-2");
  assert.equal(chat.row.value, undefined);
  assert.equal(chat.talk.value, undefined);
});

test("an event without a row is damaged", () => {
  const { chat, send } = open();
  chat.lease("lease-1");
  chat.watch("work-1");
  send({ ...eventOf(page("a")), row: undefined } as never);
  assert.equal(chat.talk.value, undefined);
  assert.notEqual(chat.trouble.value, undefined);
});

const unread = pageOf([], { generation: "", status: "Waiting" });
const cleared = pageOf([], { generation: "g2", status: "Cleared" });

test.for([true, false])(
  "an empty page before the first read keeps the words, following: %s",
  (isFollowing) => {
    const { chat, send } = open();
    chat.lease("lease-1");
    chat.watch("work-1");
    send(eventOf(page("a", "b")));
    chat.place = { isFollowing };

    chat.lease("lease-2");
    send(eventOf(unread, { lease: "lease-2" }));
    assert.equal(ids(chat), "a b");
    assert.equal(chat.talk.value?.behind, undefined);
    assert.equal(chat.status.value, "Waiting");
    chat.goToNow();
    assert.equal(ids(chat), "a b");

    send(eventOf(page("b", "c"), { lease: "lease-2" }));
    assert.equal(ids(chat), "a b c");
  },
);

const ABSENCES: Record<string, (chat: Chat) => void> = {
  "another tab"(chat) {
    chat.rest();
    chat.watch("work-1");
  },
  "another app": (chat) => chat.leave(),
};

test.for(Object.entries(ABSENCES))(
  "a reader who returns from %s finds no words of a cleared agent",
  ([, leave]) => {
    const { chat, send } = watching();
    send(eventOf(page("a")));
    chat.place = { isFollowing: false };
    leave(chat);
    chat.lease("lease-2");
    send(eventOf(unread, { lease: "lease-2" }));
    assert.equal(ids(chat), "a");
    send(eventOf(cleared, { lease: "lease-2" }));
    assert.equal(ids(chat), "");
    assert.equal(chat.place.isFollowing, true);
  },
);

test("a reader who returns to another conversation finds its words", () => {
  const { chat, send } = watching();
  send(eventOf(page("a")));
  chat.place = { isFollowing: false };
  chat.leave();
  chat.lease("lease-2");
  send(eventOf({ ...page("b"), generation: "g2" }, { lease: "lease-2" }));
  assert.equal(ids(chat), "b");
  assert.equal(chat.talk.value?.behind, undefined);
});

test("a reader who stays keeps the words through a new stream", () => {
  const { chat, send } = watching();
  send(eventOf(page("a")));
  chat.place = { isFollowing: false };
  chat.unlease();
  chat.lease("lease-2");
  send(eventOf({ ...page("b"), generation: "g2" }, { lease: "lease-2" }));
  assert.equal(ids(chat), "a");
  assert.equal(chat.talk.value?.behind, "session");
});

test("a closed conversation is forgotten, and the pace stays", async () => {
  const { chat, sent, send } = watching();
  send(eventOf(page("a")));
  chat.place = { isFollowing: false };
  send(eventOf(page("y")));
  chat.close();
  assert.equal(ids(chat), "a");

  chat.watch("work-1");
  assert.equal(chat.talk.value, undefined);
  assert.equal(chat.status.value, "");
  chat.goToNow();
  assert.equal(chat.talk.value, undefined);
  assert.equal(sent.length, 2);
  await wait(1_100);
  assert.deepEqual(sent.at(-1)?.[1], { lease: "lease-1", epoch: 3, agent: "work-1" });
});

test("a closed conversation is gone once its page has left", () => {
  const { chat, send } = watching();
  send(eventOf(page("a")));
  chat.close();
  chat.rest();
  assert.equal(chat.talk.value, undefined);
});

test("old words stay marked through an empty page of a new stream", async () => {
  const { chat, send } = watching();
  send(eventOf(page("a")));
  chat.unlease();
  await wait(1_000);
  assert.equal(chat.isOld.value, true);

  chat.lease("lease-2");
  send(eventOf(unread, { lease: "lease-2" }));
  assert.equal(chat.isOld.value, true);
  await wait(5_000);
  assert.equal(chat.isOld.value, true);
  send(eventOf(page("a"), { lease: "lease-2" }));
  assert.equal(chat.isOld.value, false);
});

test("an empty page that comes fast does not pass old words off as live", async () => {
  const { chat, send } = watching();
  send(eventOf(page("a")));
  chat.lease("lease-2");
  send(eventOf(unread, { lease: "lease-2" }));
  assert.equal(chat.isOld.value, false);
  await wait(1_000);
  assert.equal(chat.isOld.value, true);
});

test("a conversation without words is never old", async () => {
  const { chat, send } = watching();
  send(eventOf(unread));
  await wait(60_000);
  assert.equal(chat.isOld.value, false);
});

test("a conversation loads until its first words, eight seconds at most", async () => {
  const { chat, send } = watching();
  send(eventOf(unread));
  assert.equal(chat.isLoading.value, true);
  send(eventOf(page("a")));
  assert.equal(chat.isLoading.value, false);

  chat.watch("work-2");
  await wait(1_100);
  send(eventOf(unread, { epoch: 2, agent: "work-2" }));
  await wait(7_900);
  assert.equal(chat.isLoading.value, true);
  await wait(100);
  assert.equal(chat.isLoading.value, false);
});

test.for([true, false])(
  "a lost stream ends the first loading, after an empty page: %s",
  (isEmptyPage) => {
    const { chat, send } = watching();

    if (isEmptyPage) {
      send(eventOf(unread));
    }

    assert.equal(chat.isLoading.value, true);
    chat.unlease();
    assert.equal(chat.isLoading.value, false);

    chat.lease("lease-2");
    assert.equal(chat.isLoading.value, false);
    send(eventOf(unread, { lease: "lease-2" }));
    assert.equal(chat.isLoading.value, false);

    chat.watch("work-2");
    assert.equal(chat.isLoading.value, true);
  },
);

test("an agent without a row does not load", () => {
  const { chat, send } = watching();
  send(eventOf(unread, { row: null }));
  assert.equal(chat.isLoading.value, false);
});

const olderPage = (before: string | null, ...names: string[]) =>
  eventOf({ ...page(...names), before });

test("earlier steps wait until the page stands still", async () => {
  const { chat, send } = watching([204, olderPage("p1", "x")]);
  send(eventOf(page("a")));
  const still = Promise.withResolvers<void>();
  const loaded = chat.loadEarlier({ ...reader, still: () => still.promise });
  await wait(1_000);
  assert.equal(ids(chat), "a");
  assert.equal(chat.earlier.value, "loading");

  still.resolve();
  await loaded;
  assert.equal(ids(chat), "x a");
});

test("nothing earlier is asked for without a proven page, for a gone agent or after leaving", async () => {
  const { chat, sent, send } = watching([]);
  await chat.loadEarlier(reader);
  send(eventOf(page("a")));
  chat.lease("lease-2");
  send(eventOf(unread, { lease: "lease-2" }));
  await chat.loadEarlier(reader);
  send(eventOf(page("a"), { lease: "lease-2" }));
  send(eventOf(page("a"), { lease: "lease-2", row: null }));
  await chat.loadEarlier(reader);
  send(eventOf(page("a"), { lease: "lease-2" }));
  chat.leave();
  await chat.loadEarlier(reader);

  assert.equal(sent.filter(([path]) => path === "/api/chat/earlier").length, 0);
});

test("an earlier page that leads nowhere is a failure", async () => {
  const { chat, send } = watching([204, olderPage("p0", "x")]);
  send(eventOf(page("a")));
  await chat.loadEarlier(reader);
  assert.equal(chat.earlier.value, "failed");
});

test("an earlier page for words that went on is dropped without a word", async () => {
  const { chat, send } = watching([204, olderPage("p1", "x")]);
  send(eventOf(page("a")));
  const loaded = chat.loadEarlier(reader);
  send(eventOf({ ...page("z"), before: "p7" }));
  await loaded;
  await wait(0);
  assert.equal(ids(chat), "z");
  assert.equal(chat.earlier.value, "idle");
});

test.for([true, false])("a busy agent loses no words, follows the end: %s", async (isFollowing) => {
  const { chat, sent, send } = watching([
    204,
    olderPage("p6", "c", "d"),
    olderPage("p5", "a", "b"),
  ]);
  send(eventOf(page("x", "a")));
  chat.place = { isFollowing };
  send(olderPage("p7", "y"));
  send(olderPage("p7", "y", "z"));
  assert.equal(ids(chat), "x a");
  await wait(0);
  assert.equal(ids(chat), "x a b c d y z");
  assert.equal(chat.talk.value?.behind, undefined);
  assert.equal(chat.talk.value?.before, "p0");
  assert.equal(sent.length, 3);
});

test("a gap of more than three pages starts anew with what was read", async () => {
  const pages = ["r", "q", "p", "o"].map((name, at) => olderPage(`p${9 - at}`, name));
  const { chat, sent, send } = watching([204, ...pages]);
  send(eventOf(page("a")));
  send(olderPage("p20", "z"));
  await wait(0);
  assert.equal(ids(chat), "p q r z");
  assert.equal(chat.talk.value?.before, "p7");
  assert.equal(sent.length, 4);
});

test("a cleared conversation takes its open gap with it", async () => {
  const { chat, send } = watching([204, 409]);
  send(eventOf(page("a")));
  send(olderPage("p7", "z"));
  assert.equal(ids(chat), "a");
  send(eventOf(cleared));
  await wait(0);
  assert.equal(ids(chat), "");
});

test("a window without news changes nothing", () => {
  const { chat, send } = watching();
  send(eventOf(page("a", "b")));
  const talk = chat.talk.value;
  send(eventOf({ ...page("b"), before: "p1", status: "Still testing…" }));
  assert.equal(chat.talk.value, talk);
  assert.equal(chat.status.value, "Still testing…");
});

test("a full memory asks for nothing until there is room above the reader", async () => {
  const { chat, sent, send } = watching([204, olderPage("p1", "x")]);
  const names = Array.from({ length: 600 }, (_, at) => `n${at}`);
  send(eventOf(page(...names)));
  await chat.loadEarlier(reader);
  assert.equal(chat.earlier.value, "full");
  assert.equal(sent.length, 1);

  await chat.loadEarlier({ ...reader, near: () => "n300" });
  assert.equal(chat.earlier.value, "idle");
  assert.equal(ids(chat)?.startsWith("x n0 "), true);
});

test("only a page that has stopped trying recovers", async () => {
  const { chat, sent } = open([409, 409, 409, 409]);
  chat.recover();
  chat.lease("lease-1");
  chat.watch("work-1", "seat-1");
  await wait(1_000);
  chat.recover();
  assert.equal(sent.length, 1);
  await wait(20_000);
  assert.equal(chat.trouble.value?.isOver, true);
  assert.equal(sent.length, 4);

  chat.recover();
  await wait(0);
  assert.equal(sent.length, 5);
  assert.deepEqual(sent[4]?.[1], {
    lease: "lease-1",
    epoch: 5,
    agent: "work-1",
    seat: "seat-1",
  });
});

test("an agent that gets another seat is asked for again", async () => {
  const { chat, sent } = open();
  chat.lease("lease-1");
  chat.watch("work-1", "seat-1");
  chat.watch("work-1", "seat-1");
  await wait(2_000);
  assert.equal(sent.length, 1);
  chat.watch("work-1", "seat-2");
  await wait(2_000);
  assert.deepEqual(sent[1]?.[1], {
    lease: "lease-1",
    epoch: 2,
    agent: "work-1",
    seat: "seat-2",
  });
});

const quiet = (before: string | null) => eventOf(pageOf([], { before }));

test("an empty page after the unread one brings the cursor to the words", async () => {
  const { chat, send } = watching([204, olderPage(null, "a")]);
  send(eventOf(unread));
  send(quiet("p1"));
  await chat.loadEarlier(reader);
  assert.equal(ids(chat), "a");
});

test("a conversation without words says so after eight seconds, until they come", async () => {
  const { chat, sent, send } = watching();
  send(eventOf(unread));
  await wait(7_900);
  assert.equal(chat.isQuiet.value, false);
  await wait(100);
  assert.equal(chat.isQuiet.value, true);
  send(quiet(null));
  chat.unlease();
  chat.lease("lease-2");
  assert.equal(chat.isQuiet.value, true);

  chat.tryAgain();
  assert.equal(chat.isQuiet.value, false);
  assert.equal(chat.isLoading.value, true);
  await wait(8_000);
  assert.equal(chat.isQuiet.value, true);
  assert.equal(sent.length, 3);
  send(eventOf(page("a"), { lease: "lease-2", epoch: 2 }));
  assert.equal(chat.isQuiet.value, false);
});
