import { withLatest } from "#app/chat/talk.ts";
import { Chat } from "#app/live/Chat.ts";
import { Kept, KEPT, type KeptChat } from "#app/live/Kept.ts";
import type { AgentRow } from "#app/types/AgentRow.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";
import type { ChatSelection } from "#app/types/ChatSelection.ts";
import { empty, lone } from "#test/agents/sample.ts";
import { eventOf, item, pageOf } from "#test/chat/sample.ts";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

const agents = Array.from({ length: KEPT.chats + 1 }, (_, at) => `work-${at}`);

const chatOf = (agent: string, items: ChatItem[] = [item(agent)]): KeptChat => ({
  agent,
  seat: `seat of ${agent}`,
  talk: withLatest(undefined, pageOf(items), false),
  place: { isFollowing: true },
  openSteps: new Set(),
});
const keptOf = (kept: Kept, names: string[]) =>
  names.filter((agent) => kept.take({ agent, seat: `seat of ${agent}` }));
const keepAll = (chats: KeptChat[]) => {
  const kept = new Kept();
  chats.forEach((chat) => kept.keep(chat));

  return kept;
};

test("the chat that was not seen longest goes first", () => {
  const kept = keepAll(agents.slice(0, KEPT.chats).map((agent) => chatOf(agent)));
  const first = kept.take({ agent: "work-0", seat: "seat of work-0" });
  assert.ok(first);
  kept.keep(first);
  kept.keep(chatOf("work-8"));
  assert.deepEqual(
    keptOf(kept, agents),
    agents.filter((agent) => agent !== "work-1"),
  );
});

const many = (count: number, letters: number) =>
  Array.from({ length: count }, (_, at) => item(`n${at}`, "Agent", "x".repeat(letters)));

test.each([
  ["items", many(KEPT.items / 4, 1)],
  ["letters", many(4, KEPT.letters / 16 - 2)],
])("all kept chats share one limit of %s", (_, items) => {
  const names = agents.slice(0, 5);
  const kept = keepAll(names.map((agent) => chatOf(agent, items)));
  assert.deepEqual(keptOf(kept, names), names.slice(1));
});

test("the waiting page of a reader counts too", () => {
  const items = many(KEPT.items / 4, 1);
  const names = agents.slice(0, 3);
  const kept = keepAll(names.map((agent) => ({ ...chatOf(agent, items), newest: pageOf(items) })));
  assert.deepEqual(keptOf(kept, names), names.slice(1));
});

const rowIn = (id: string, seat = "lead"): AgentRow => ({ ...lone, id, seat });
const listOf = (ids: string[], more: Partial<AgentsSnapshot> = {}): AgentsSnapshot => ({
  ...empty,
  others: ids.map((id) => rowIn(id)),
  ...more,
});
const stale = { status: { ...empty.status, kind: "Stale" } } as Partial<AgentsSnapshot>;

test.each<[string, AgentsSnapshot[], boolean]>([
  ["the only one that follows", [listOf(["old"]), listOf(["next"])], true],
  ["nobody without a list", [], false],
  ["nobody from a list with gaps", [listOf(["next"], { omitted: 1 })], false],
  ["nobody from an old list", [listOf(["next"], stale)], false],
  ["nobody while the agent is there", [listOf(["old"])], false],
  ["no known neighbour", [listOf(["old", "next"]), listOf(["next"])], false],
  ["no one of several", [listOf(["next", "third"])], false],
  ["no heir of a neighbour", [listOf(["old", "third"]), listOf(["next"])], false],
  [
    "no one that a list with gaps named",
    [listOf(["next"], { omitted: 1 }), listOf(["next"])],
    false,
  ],
])("the words of a seat go to %s", (_, lists, isTaken) => {
  const kept = keepAll([{ ...chatOf("old"), seat: "lead" }]);
  lists.forEach((list) => kept.see(list));
  assert.equal(kept.take({ agent: "next", seat: "other" }), undefined);
  assert.equal(kept.take({ agent: "next", seat: "lead" })?.agent, isTaken ? "old" : undefined);
});

test("two kept chats of one seat leave no successor", () => {
  const kept = keepAll([
    { ...chatOf("old"), seat: "lead" },
    { ...chatOf("older"), seat: "lead" },
  ]);
  kept.see(listOf(["next"]));
  assert.equal(kept.take({ agent: "next", seat: "lead" }), undefined);
});

test("an agent in another seat does not get the words of its id", () => {
  const kept = keepAll([chatOf("work-1")]);
  assert.equal(kept.take({ agent: "work-1", seat: "new" }), undefined);
});

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

/** A reader of "a b" went to another agent and came back. */
function comeBack() {
  const asked: ChatSelection[] = [];
  const chat = new Chat({
    isConfirmed: () => true,
    lock() {},
    post(_, body) {
      asked.push(body as ChatSelection);

      return Promise.resolve(new Response(null, { status: 204 }));
    },
  });
  const send = (page: ChatPage, lease = "lease-2") =>
    chat.receive(JSON.stringify(eventOf(page, { lease })));
  chat.watch("work-1", "s1");
  chat.lease("lease-1");
  send(pageOf([item("a"), item("b")], { before: "p0" }), "lease-1");
  const place = { isFollowing: false };
  const openSteps = new Set(["a"]);
  chat.place = place;
  chat.openSteps.value = openSteps;
  chat.watch("work-2", "s2");
  const other = { talk: chat.talk.value, place: chat.place, steps: chat.openSteps.value.size };
  chat.watch("work-1", "s1");
  chat.lease("lease-2");

  return { chat, asked, send, place, other };
}

const ids = (chat: Chat) => chat.talk.value?.items.map(({ id }) => id).join(" ");
const unread = pageOf([], { generation: "", status: "Waiting" });

test("each agent has its own words, place and open steps", () => {
  const { chat, place, other } = comeBack();
  assert.deepEqual(other, { talk: undefined, place: { isFollowing: true }, steps: 0 });
  assert.equal(ids(chat), "a b");
  assert.equal(chat.place, place);
  assert.deepEqual([...chat.openSteps.value], ["a"]);
  assert.equal(chat.isLoading.value, false);
  assert.equal(chat.isProven.value, false);
});

test("new words of the same conversation go on behind the kept ones", () => {
  const { chat, send, place } = comeBack();
  send(unread);
  assert.equal(ids(chat), "a b");
  send(pageOf([item("b"), item("c")], { before: "p1" }));
  assert.equal(ids(chat), "a b c");
  assert.equal(chat.talk.value?.before, "p0");
  assert.equal(chat.place, place);
});

test("another conversation takes the place of the kept words, also for a reader", () => {
  const { chat, send } = comeBack();
  send(unread);
  send(pageOf([item("x")], { generation: "g2" }));
  assert.equal(ids(chat), "x");
  assert.equal(chat.talk.value?.behind, undefined);
  assert.equal(chat.place.isFollowing, true);
});

test.each([
  ["after the unread page", [unread, pageOf([], { generation: "g2" })]],
  ["at once", [pageOf([], { generation: "g2" })]],
  ["with a cursor", [pageOf([], { generation: "g2", before: "p9" })]],
])("a cleared agent without words leaves no kept ones, %s", (_, pages) => {
  const { chat, send } = comeBack();
  pages.forEach((page) => send(page));
  assert.equal(ids(chat), "");
  assert.equal(chat.place.isFollowing, true);
});

test("a reader who is back keeps the words when a new session starts later", () => {
  const { chat, send } = comeBack();
  send(pageOf([item("a"), item("b")], { before: "p0" }));
  send(pageOf([item("x")], { generation: "g2" }));
  assert.equal(ids(chat), "a b");
  assert.equal(chat.talk.value?.behind, "session");
});

test("a hidden chat comes back, a forgotten one does not", () => {
  const { chat } = comeBack();
  chat.hide();
  assert.equal(chat.talk.value, undefined);
  chat.watch("work-1", "s1");
  assert.equal(ids(chat), "a b");

  chat.hide();
  chat.forgetKept();
  chat.watch("work-1", "s1");
  assert.equal(chat.talk.value, undefined);
});

test("kept chats ask for nothing and run no timer", async () => {
  const { chat, asked } = comeBack();
  chat.hide();
  asked.length = 0;
  chat.lease("lease-3");
  assert.equal(vi.getTimerCount(), 0);
  await vi.advanceTimersByTimeAsync(600_000);
  assert.deepEqual(asked, []);
});

test("a cleared agent takes its gap with it", async () => {
  const { chat, send } = comeBack();
  chat.place = { isFollowing: true };
  send(pageOf([item("y")], { before: "p8" }));
  assert.equal(ids(chat), "a b");
  send(pageOf([], { generation: "g2" }));
  assert.equal(ids(chat), "");
  await vi.advanceTimersByTimeAsync(10);
  assert.equal(ids(chat), "");
});

test.each([
  ["before the busy answer", 0],
  ["after the busy answer", 10],
])("a chat that closes %s leaves no timer", async (_, ms) => {
  const answer = Promise.withResolvers<Response>();
  const post = (path: string) =>
    path === "/api/chat/earlier"
      ? answer.promise
      : Promise.resolve(new Response(null, { status: 204 }));
  const chat = new Chat({ lock() {}, post, isConfirmed: () => true });
  chat.watch("work-1");
  chat.lease("lease-1");
  chat.receive(JSON.stringify(eventOf(pageOf([item("a")], { before: "p0" }))));
  const loading = chat.loadEarlier({ near: () => undefined, still: () => Promise.resolve() });
  await vi.advanceTimersByTimeAsync(0);

  if (ms > 0) {
    answer.resolve(new Response(null, { status: 429 }));
    await vi.advanceTimersByTimeAsync(ms);
  }

  chat.hide();
  answer.resolve(new Response(null, { status: 429 }));
  await vi.advanceTimersByTimeAsync(0);
  assert.equal(vi.getTimerCount(), 0);
  await loading;
});

const post = () => Promise.resolve(new Response(null, { status: 204 }));

test("kept words wait for a confirmed session", () => {
  let isConfirmed = true;
  const chat = new Chat({ lock() {}, post, isConfirmed: () => isConfirmed });
  chat.watch("work-1", "s1");
  chat.lease("lease-1");
  chat.receive(JSON.stringify(eventOf(pageOf([item("a")]))));
  const place = { isFollowing: false };
  chat.place = place;
  chat.close();
  chat.leave();
  isConfirmed = false;
  chat.watch("work-1", "s1");
  assert.equal(chat.talk.value, undefined);
  chat.lease("lease-2");
  assert.equal(chat.talk.value, undefined);
  isConfirmed = true;
  chat.lease("lease-3");
  assert.equal(ids(chat), "a");
  assert.equal(chat.place, place);
});
