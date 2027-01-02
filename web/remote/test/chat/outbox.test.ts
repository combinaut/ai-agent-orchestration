import { DRAFTS_KEY, forgetKept, KEY, LIMITS, readKept } from "#app/chat/draft.ts";
import { type Address, Outbox } from "#app/chat/outbox.ts";
import type { ChatSend } from "#app/types/ChatSend.ts";
import type { ChatSent } from "#app/types/ChatSent.ts";
import assert from "node:assert/strict";
import { watch } from "vue";
import { afterEach, beforeEach, test, vi } from "vitest";

beforeEach(() => {
  vi.useFakeTimers();
  localStorage.clear();
});
/** The pages of a test. They hear the storage of the next test too. */
const pages: Outbox[] = [];
afterEach(() => {
  pages.splice(0).forEach((box) => box.pause());
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const wait = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
const row = (id: string, more: Partial<ChatSent> = {}): ChatSent => ({
  id,
  state: "sent",
  waits: "wake",
  why: null,
  at_utc: 1,
  ...more,
});

const LATER = { "retry-after": "60" };
type Answer = number | "lost" | "down";

const refuse = (answer: Answer) =>
  typeof answer === "string"
    ? undefined
    : new Response(null, { status: answer, headers: answer === 429 ? LATER : {} });

/** Each send takes the next status; 200 stores the row, and "lost" stores it without an answer. */
function open(
  answers: (Answer | Promise<Answer>)[] = [],
  statuses: (number | Promise<number>)[] = [],
) {
  const rows = new Map<string, ChatSent>();
  const sends: ChatSend[] = [];
  const asks: string[][] = [];
  const at: { now?: Address | undefined } = { now: { lease: "l1", epoch: 1 } };

  async function tell(ids: string[]) {
    asks.push(ids);
    const list = ids.map((id) => rows.get(id) ?? row(id, { state: "unknown", waits: null }));
    const status = await (statuses.shift() ?? 200);

    return status === 200 ? new Response(JSON.stringify(list)) : refuse(status);
  }

  async function take(send: ChatSend) {
    sends.push(send);
    const answer = await (answers.shift() ?? 200);

    if (answer === 200 || answer === "lost") {
      rows.set(send.id, rows.get(send.id) ?? row(send.id));
    }

    return answer === 200 ? new Response(JSON.stringify(rows.get(send.id))) : refuse(answer);
  }

  const post = async (path: string, body: unknown) =>
    path === "/api/chat/sent" ? tell((body as { ids: string[] }).ids) : take(body as ChatSend);
  const box = new Outbox({ post, address: () => at.now });
  pages.push(box);
  box.resume("a");

  return { box, rows, sends, asks, at, first: () => box.kept.value.messages[0] };
}

function say(box: Outbox, text = "Hello", seat = "a") {
  box.write(seat, text);

  return box.send(seat);
}

test("a message goes out once, trimmed, and its field is empty", async () => {
  const { box, sends, first } = open();
  await say(box, " Hello\n");
  assert.equal(first()?.state, "sending");
  await wait();
  assert.equal(first()?.state, "sent");
  assert.equal(box.draftOf("a"), "");
  assert.deepEqual(sends, [
    { lease: "l1", epoch: 1, id: first()?.id, text: "Hello", again: false },
  ]);
  assert.match(first()?.id ?? "", /^[0-9a-f]{8}-[0-9a-f]{4}-4/);
});

test.each(["lost", "down", 503, 410, 409] as const)(
  "after %s only the same id goes again",
  async (answer) => {
    const { box, sends, first } = open([answer, answer]);
    await say(box);
    await wait(999);
    assert.equal(sends.length, 1);
    await wait(1);
    assert.equal(sends.length, answer === "lost" ? 1 : 2);
    await wait(7_000);
    assert.equal(new Set(sends.map(({ id }) => id)).size, 1);
    assert.equal(sends.length, answer === "lost" ? 1 : 3);
    assert.equal(first()?.state, "sent");
  },
);

test("after two retries the message is not sent, and the button sends the same id", async () => {
  const { box, sends, first } = open([503, 503, 503]);
  await say(box);
  await wait(60_000);
  assert.equal(sends.length, 3);
  assert.equal(first()?.state, "not_sent");
  box.sendAgain(first()?.id ?? "");
  await wait();
  assert.equal(first()?.state, "sent");
  assert.equal(sends[3]?.id, sends[0]?.id);
  assert.equal(sends[3]?.again, false);
});

test("an old choice waits for the next one", async () => {
  const { box, sends, at } = open([409]);
  await say(box);
  at.now = { lease: "l2", epoch: 1 };
  box.resume("a");
  await wait(1_000);
  assert.deepEqual(
    sends.map(({ lease }) => lease),
    ["l1", "l2"],
  );
  assert.equal(sends[0]?.id, sends[1]?.id);
});

test.each([
  [404, "This agent has ended"],
  [413, "Too long"],
  [422, "Not sent"],
  [424, "This agent can't get messages from this app yet."],
])("%s gives the words back with %s", async (status, notice) => {
  const { box, sends, first } = open([status]);
  await say(box);
  box.write("a", "More");
  await wait(60_000);
  assert.equal(sends.length, 1);
  assert.equal(first(), undefined);
  assert.equal(box.draftOf("a"), "Hello\nMore");
  assert.equal(box.notices.value["a"], notice);
});

test("401 keeps message and draft over a reload, and the same id goes after the sign-in", async () => {
  const { box, sends } = open([401]);
  await say(box);
  await wait();
  box.write("a", "Draft");
  box.reload();
  assert.equal(box.draftOf("a"), "Draft");
  const next = open();
  await wait(1_000);
  assert.equal(next.sends[0]?.id, sends[0]?.id);
  assert.equal(next.sends.length, 1);
});

test("nothing stays after a sign-out", async () => {
  const { box } = open([503]);
  await say(box);
  box.write("a", "Draft");
  forgetKept();
  box.reload();
  assert.deepEqual(box.kept.value, { drafts: {}, messages: [] });
});

test("a late message goes again in a new round under its id", async () => {
  const { box, rows, sends, first } = open();
  await say(box);
  await wait();
  const id = first()?.id ?? "";
  box.sendAgain(id);
  assert.equal(sends.length, 1);
  rows.set(id, row(id, { waits: "late" }));
  await wait(3_000);
  assert.equal(first()?.waits, "late");
  box.sendAgain(id);
  await wait();
  assert.deepEqual([sends[1]?.id, sends[1]?.again], [id, true]);
});

test.each(["ended", "signed_out", "expired"] as const)(
  "a message that the Mac closed as %s goes again under a new id",
  async (why) => {
    const { box, rows, sends, first } = open();
    await say(box);
    await wait();
    const id = first()?.id ?? "";
    rows.set(id, row(id, { state: "not_sent", waits: null, why }));
    await wait(3_000);
    assert.equal(first()?.why, why);
    box.sendAgain(id);
    await wait();
    assert.notEqual(sends[1]?.id, id);
    assert.equal(sends[1]?.again, false);
  },
);

test("the state is asked for every 3 seconds until the message is read", async () => {
  const { box, rows, asks, first } = open();
  await say(box);
  await wait(6_000);
  assert.equal(asks.length, 2);
  const id = first()?.id ?? "";
  rows.set(id, row(id, { state: "read", waits: null }));
  await wait(60_000);
  assert.equal(asks.length, 3);
  assert.equal(first()?.state, "read");
});

test("a page out of view asks for nothing", async () => {
  const { box, asks } = open();
  await say(box);
  await wait();
  box.pause();
  await wait(60_000);
  assert.equal(asks.length, 0);
});

/** What a browser tells the other tabs after a change. */
const tell = () =>
  dispatchEvent(new StorageEvent("storage", { key: KEY, newValue: localStorage.getItem(KEY) }));

test("the last writer of two tabs keeps the draft, and no tab loses a message", async () => {
  const one = open();
  const two = open();
  await say(one.box, "First");
  await wait();
  two.box.write("a", "Draft of two");
  await say(two.box, "Second");
  two.box.write("a", "Draft of two");
  await wait();
  one.box.write("a", "Draft of one");
  const { drafts, messages } = readKept();
  assert.equal(drafts["a"]?.text, "Draft of one");
  assert.deepEqual(
    messages.map(({ text, state }) => [text, state]),
    [
      ["First", "sent"],
      ["Second", "sent"],
    ],
  );
  tell();
  assert.deepEqual(two.box.kept.value, one.box.kept.value);
});

/** The first tab still waits for its answer when the second one sends the message too. */
async function sendInBoth(answer: Answer) {
  const slow = later();
  const one = open([slow.answer]);
  const two = open([answer]);
  await say(one.box);
  await wait();
  tell();
  await wait(3_000);
  assert.deepEqual([one.sends.length, two.sends.length], [1, 1]);
  assert.equal(one.sends[0]?.id, two.sends[0]?.id);

  return slow;
}

test("a message that two tabs send has one id, and its words come back once", async () => {
  const slow = await sendInBoth(404);
  slow.give(404);
  await wait();
  const { drafts, messages } = readKept();
  assert.deepEqual([drafts["a"]?.text, messages], ["Hello", []]);
});

test("a tab without an answer leaves the answer of the other tab", async () => {
  const slow = await sendInBoth(200);
  slow.give(503);
  await wait();
  assert.equal(readKept().messages[0]?.state, "sent");
});

test("a sign-out in one tab leaves no words in the other", async () => {
  const { box } = open();
  await say(box);
  box.write("a", "Draft");
  forgetKept();
  tell();
  box.write("b", "New");
  const { drafts, messages } = readKept();
  assert.deepEqual([Object.keys(drafts), messages], [["b"], []]);
});

test("a closed storage leaves the words in the page", async () => {
  vi.stubGlobal("localStorage", {
    getItem: () => null,
    setItem: () => {
      throw new Error("closed");
    },
  });
  const { box, first } = open();
  await say(box);
  box.write("a", "Draft");
  await wait();
  assert.equal(first()?.state, "sent");
  assert.equal(box.draftOf("a"), "Draft");
});

test("long words, and more messages than fit, stay in the field", async () => {
  const { box, at } = open();
  assert.equal(await say(box, "é".repeat(LIMITS.bytes / 2 + 1)), false);
  assert.equal(box.notices.value["a"], "Too long");
  at.now = undefined;

  for (let count = 0; count < LIMITS.messages; count += 1) {
    // oxlint-disable-next-line no-await-in-loop
    assert.equal(await say(box), true);
  }

  assert.equal(await say(box), false);
  assert.equal(box.draftOf("a"), "Hello");
  assert.equal(box.kept.value.messages.length, LIMITS.messages);
});

test("the oldest draft leaves when there are too many", () => {
  const { box } = open();

  for (let count = 0; count <= LIMITS.drafts; count += 1) {
    box.write(`a${count}`, "x");
  }

  assert.equal(box.draftOf("a0"), "");
  assert.equal(box.draftOf("a1"), "x");
});

test("an answer without news changes nothing on the page", async () => {
  const { box, asks } = open();
  await say(box);
  await wait();
  let changes = 0;
  watch(box.kept, () => (changes += 1), { deep: true, flush: "sync" });
  await wait(9_000);
  assert.equal(asks.length, 3);
  assert.equal(changes, 0);
});

test("typing leaves the messages as they are", async () => {
  const { box } = open();
  await say(box);
  await wait();
  const { messages } = box.kept.value;
  box.write("a", "Draft");
  assert.equal(box.kept.value.messages, messages);
});

/** An answer that the test gives later. */
function later() {
  const { promise, resolve } = Promise.withResolvers<Answer>();

  return { answer: promise, give: resolve };
}

const DAY_MS = 86_400_000;

test.each([
  ["sent", []],
  ["sent without an answer", ["lost"]],
] as const)("an order that was %s long ago never goes again by itself", async (_, answers) => {
  const { box, sends } = open([...answers]);
  await say(box);
  await wait();
  box.pause();
  await wait(8 * DAY_MS);
  const next = open();
  await wait(60_000);
  assert.deepEqual([sends.length, next.sends.length], [1, 0]);
  assert.equal(next.first()?.state, "unknown");
  next.box.sendAgain(next.first()?.id ?? "");
  await wait();
  assert.equal(next.sends.length, 1);
  assert.equal(next.first()?.state, "sent");
});

test("a new round of a message that the Mac forgot is for the owner to decide", async () => {
  const { box, rows, sends, first } = open([200, "down"]);
  await say(box);
  await wait();
  const id = first()?.id ?? "";
  rows.set(id, row(id, { waits: "late" }));
  await wait(3_000);
  box.sendAgain(id);
  rows.clear();
  await wait(60_000);
  assert.equal(sends.length, 2);
  assert.equal(first()?.state, "unknown");
});

test.each([429, 503, "down"] as const)(
  "a message that the Mac may have is never Not sent, also after %s",
  async (trouble) => {
    const status = trouble === "down" ? 503 : trouble;
    const { box, sends, first } = open(
      ["lost", trouble, trouble, trouble],
      Array.from({ length: 5 }, () => status),
    );
    await say(box);
    const seen = new Set<string | undefined>();
    watch(box.kept, () => seen.add(first()?.state), { deep: true, flush: "sync" });
    await wait(360_000);
    assert.equal(sends.length, 1);
    assert.equal(first()?.state, "sent");
    assert.equal(seen.has("not_sent"), false);
  },
);

test("a late message whose new round fails keeps the state of the Mac", async () => {
  const { box, rows, first } = open([200, 503, 503, 503]);
  await say(box);
  await wait();
  const id = first()?.id ?? "";
  rows.set(id, row(id, { waits: "late" }));
  await wait(3_000);
  box.sendAgain(id);
  rows.set(id, row(id, { state: "read", waits: null }));
  await wait(60_000);
  assert.equal(first()?.state, "read");
});

test("a 429 holds the message for as long as the Mac says, also in a new page", async () => {
  const { box, sends } = open([429]);
  await say(box);
  await wait(30_000);
  box.pause();
  const next = open();
  await wait(29_999);
  assert.deepEqual([sends.length, next.sends.length], [1, 0]);
  await wait(1);
  assert.equal(next.sends.length, 1);
});

test("a 429 holds the questions for as long as the Mac says", async () => {
  const { box, asks } = open([], [429]);
  await say(box);
  await wait(3_000);
  box.pause();
  box.resume("a");
  await wait(59_999);
  assert.equal(asks.length, 1);
  await wait(1);
  assert.equal(asks.length, 2);
});

test("two tabs that send one draft make one message", async () => {
  const one = open();
  one.box.write("a", "Hello");
  const two = open();
  assert.deepEqual(await Promise.all([one.box.send("a"), two.box.send("a")]), [true, false]);
  await wait();
  assert.equal(readKept().messages.length, 1);
  assert.equal(two.box.draftOf("a"), "");
});

test("a tab does not send a draft that the other tab has changed", async () => {
  const one = open();
  one.box.write("a", "Hello");
  const two = open();
  one.box.write("a", "Hello you");
  assert.equal(await two.box.send("a"), false);
  assert.equal(two.box.draftOf("a"), "Hello you");
});

test("the draft becomes a message under the lock of all tabs", async () => {
  const held: string[] = [];
  const request = async (name: string, ...rest: unknown[]) => {
    held.push(name);

    return (rest.at(-1) as () => unknown)();
  };
  vi.stubGlobal("navigator", { locks: { request } });
  const { box } = open();
  assert.equal(await say(box), true);
  assert.equal(held.filter((name) => name === KEY).length, 1);
});

test.each([503, "down", 200] as const)(
  "a slow send that ends with %s holds up no other agent",
  async (end) => {
    const slow = later();
    const { box, sends } = open([slow.answer]);
    await say(box);
    await wait();
    box.resume("b");
    await say(box, "To b", "b");
    await wait();
    assert.deepEqual(
      sends.map(({ text }) => text),
      ["Hello", "To b"],
    );
    slow.give(end);
    await wait(60_000);
    const states = box.kept.value.messages.map(({ seat, state }) => [seat, state]);
    assert.deepEqual(states[1], ["b", "sent"]);
    assert.equal(sends.length, 2);
  },
);

test("a Mac that takes no messages does not end the agent", async () => {
  const { box, first } = open([404], [404]);
  await say(box);
  await wait();
  assert.equal(first(), undefined);
  assert.equal(box.draftOf("a"), "Hello");
  assert.equal(box.notices.value["a"], "This Mac cannot take messages yet");
});

/** A storage that refuses to write while `isFull` is set. */
function smallStorage() {
  const real = localStorage;
  const small = { isFull: false, writes: 0 };
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => real.getItem(key),
    removeItem: (key: string) => real.removeItem(key),
    setItem(key: string, text: string) {
      small.writes += 1;

      if (small.isFull) {
        throw new Error("full");
      }

      real.setItem(key, text);
    },
  });

  return small;
}

test("a full storage says so and keeps the draft over the lock screen", () => {
  const small = smallStorage();
  const { box } = open();
  box.write("a", "One");
  assert.equal(box.isFull.value, false);
  small.isFull = true;
  box.write("a", "One two");
  assert.equal(box.isFull.value, true);
  box.reload();
  assert.equal(box.draftOf("a"), "One two");
  small.isFull = false;
  box.write("a", "One two three");
  assert.equal(box.isFull.value, false);
  assert.equal(readKept().drafts["a"]?.text, "One two three");
});

test("a sign-out clears the words that a full storage did not take", () => {
  const small = smallStorage();
  small.isFull = true;
  const { box } = open();
  box.write("a", "One");
  forgetKept();
  box.reload();
  assert.equal(box.draftOf("a"), "");
});

test("an answer without news writes nothing", async () => {
  const small = smallStorage();
  const { box, asks } = open();
  await say(box);
  await wait();
  const { writes } = small;
  await wait(9_000);
  assert.deepEqual([asks.length, small.writes], [3, writes]);
});

test("a send that a sleeping page finishes days later counts from its start", async () => {
  const slow = later();
  const { box, rows, sends, first } = open([slow.answer]);
  await say(box);
  await wait(8 * DAY_MS);
  slow.give("lost");
  await wait();
  rows.clear();
  await wait(60_000);
  assert.equal(sends.length, 1);
  assert.equal(first()?.state, "unknown");
});

test("another tab that types does not hold up the questions", async () => {
  const { box, asks } = open();
  await say(box);

  for (let second = 0; second < 9; second += 1) {
    tell();
    // oxlint-disable-next-line no-await-in-loop
    await wait(1_000);
  }

  assert.equal(asks.length, 3);
});

test("an answer after the sign-out leaves the storage empty", async () => {
  const slow = later();
  const { box } = open([slow.answer]);
  await say(box);
  forgetKept();
  box.reload();
  slow.give(200);
  await wait();
  assert.equal(localStorage.length, 0);
});

test("an old question does not undo the answer of the send", async () => {
  const send = Promise.withResolvers<Answer>();
  const question = Promise.withResolvers<number>();
  const { box, first } = open([send.promise], [question.promise]);
  await say(box);
  box.pause();
  box.resume("a");
  await wait();
  send.resolve(200);
  await wait();
  question.resolve(200);
  await wait();
  assert.equal(first()?.state, "sent");
});

test("a sent message that the Mac soon forgets does not go again by itself", async () => {
  const { box, rows, sends, first } = open();
  await say(box);
  await wait();
  rows.clear();
  await wait(3_000);
  assert.equal(first()?.state, "unknown");
  await wait(60_000);
  assert.equal(sends.length, 1);
});

test("the id of the draft goes to the Mac, so tabs that send the same words send the same id", async () => {
  const { box, sends } = open();
  box.write("a", "Hello");
  const { id } = readKept().drafts["a"] ?? {};
  await box.send("a");
  assert.equal(sends[0]?.id, id);
});

/** Another tab holds the lock until `free`. */
function busyLock() {
  const { promise, resolve } = Promise.withResolvers<void>();
  const request = async (name: string, ...rest: unknown[]) => {
    if (name === KEY) {
      await promise;
    }

    return (rest.at(-1) as () => unknown)();
  };
  vi.stubGlobal("navigator", { locks: { request } });

  return resolve;
}

test("words typed while the lock is taken are a new draft", async () => {
  const free = busyLock();
  const { box, sends } = open();
  box.write("a", "Hello");
  const sent = box.send("a");
  assert.equal(box.draftOf("a"), "");
  assert.equal(await box.send("a"), false);
  box.write("a", "More");
  free();
  assert.equal(await sent, true);
  await wait();
  assert.deepEqual(
    sends.map(({ text }) => text),
    ["Hello"],
  );
  assert.equal(box.draftOf("a"), "More");
});

test("a message that waits for the lock does not go out after a sign-out", async () => {
  const free = busyLock();
  const { box, sends } = open();
  box.write("a", "Old");
  const sent = box.send("a");
  box.write("a", "New");
  forgetKept();
  free();
  assert.equal(await sent, false);
  await wait(60_000);
  assert.deepEqual([sends, readKept()], [[], { drafts: {}, messages: [] }]);
});

test("a second message stays in the field while the first one waits for the lock", async () => {
  const free = busyLock();
  const { box, sends } = open();
  const first = say(box, "One");
  const second = say(box, "Two");
  assert.equal(box.draftOf("a"), "Two");
  free();
  assert.deepEqual(await Promise.all([first, second]), [true, false]);
  await wait();
  assert.equal(box.draftOf("a"), "Two");
  assert.equal(await box.send("a"), true);
  await wait();
  assert.deepEqual(
    sends.map(({ text }) => text),
    ["One", "Two"],
  );
});

test("words typed while the other tab sends the same draft stay", async () => {
  const one = open();
  one.box.write("a", "Hello");
  const free = busyLock();
  const two = open();
  const late = two.box.send("a");
  two.box.write("a", "More");
  vi.unstubAllGlobals();
  await one.box.send("a");
  free();
  await late;
  const { drafts, messages } = readKept();
  assert.equal(messages.length, 1);
  assert.equal(drafts["a"]?.text, "More");
});

test("a tab with an old choice leaves the message to the other tab", async () => {
  const one = open([409, 409]);
  await say(one.box);
  await wait(1_000);
  const two = open();
  await wait();
  assert.equal(two.sends.length, 1);
  await wait(60_000);
  assert.equal(readKept().messages[0]?.state, "sent");
});

test("a tab does not send a draft that changes while the lock is taken", async () => {
  const one = open();
  one.box.write("a", "Hello");
  const two = open();
  const free = busyLock();
  const late = two.box.send("a");
  one.box.write("a", "Hello you");
  free();
  assert.equal(await late, false);
  assert.equal(two.box.draftOf("a"), "Hello you");
});

test("a draft that is a message already makes no second one", async () => {
  const { box, first } = open();
  await say(box);
  await wait();
  const { id = "", text = "" } = first() ?? {};
  const { messages } = readKept();
  localStorage.setItem(DRAFTS_KEY, JSON.stringify({ a: { id, text } }));
  localStorage.setItem(KEY, JSON.stringify({ messages }));
  tell();
  await box.send("a");
  assert.equal(box.kept.value.messages.length, 1);
  assert.equal(box.draftOf("a"), "");
});

test("an open tab takes over the message of a tab with an old choice", async () => {
  const one = open([409, 409, 409]);
  const two = open();
  await say(one.box);
  await wait();
  tell();
  await wait();
  assert.deepEqual([one.sends.length, two.sends.length], [1, 1]);
  // Both tabs have the same Mac.
  two.rows.forEach((known, id) => one.rows.set(id, known));
  await wait(60_000);
  assert.equal(one.sends.length, 1);
  assert.equal(readKept().messages[0]?.state, "sent");
});

/** Gives each name to one holder after the other, like a browser. */
function realLocks() {
  const last = new Map<string, Promise<unknown>>();

  async function request(name: string, ...rest: unknown[]) {
    const work = rest.at(-1) as () => unknown;
    const { signal } = rest.length > 1 ? (rest[0] as LockOptions) : {};
    const turn = (last.get(name) ?? Promise.resolve()).then(() => {
      signal?.throwIfAborted();

      return work();
    });
    last.set(
      name,
      turn.catch(() => undefined),
    );

    return turn;
  }

  vi.stubGlobal("navigator", { locks: { request } });
}

test("one of two tabs sends and asks for both, until it is closed", async () => {
  realLocks();
  const one = open();
  const two = open();
  await wait();
  await say(two.box);
  tell();
  await wait(3_000);
  assert.deepEqual([one.sends.length, two.sends.length], [1, 0]);
  assert.deepEqual([one.asks.length, two.asks.length], [1, 0]);
  one.box.pause();
  await wait();
  assert.deepEqual([two.sends.length, two.asks.length], [0, 1]);
});

test("a tab with an old choice hands the agent over", async () => {
  realLocks();
  const one = open([409, 409, 409]);
  const two = open();
  await wait();
  await say(one.box);
  await wait(500);
  assert.deepEqual([one.sends.length, two.sends.length], [1, 1]);
  await wait(60_000);
  assert.equal(one.sends.length, 1);
});

test("a tab that waits for its turn sends what the storage did not take", async () => {
  realLocks();
  const small = smallStorage();
  open();
  const two = open();
  await wait();
  small.isFull = true;
  await say(two.box);
  await wait();
  assert.equal(two.first()?.state, "sent");
});

test("a chat asks only for its own messages", async () => {
  const { box, asks, rows } = open();
  await say(box);
  await wait();
  const [id] = rows.keys();
  box.resume("b");
  await wait(9_000);
  assert.equal(asks.length, 0);
  box.resume("a");
  await wait();
  assert.deepEqual(asks, [[id]]);
});

test("words that the storage did not take push out no message of another tab", async () => {
  realLocks();
  const small = smallStorage();
  const one = open();
  const two = open();
  await wait();
  small.isFull = true;
  one.box.write("a", "Long");
  small.isFull = false;
  await say(two.box);
  one.box.write("a", "x");
  const { drafts, messages } = readKept();
  assert.deepEqual([drafts["a"]?.text, messages.length], ["x", 1]);
  tell();
  await wait();
  assert.deepEqual([one.sends.length, two.sends.length], [1, 0]);
});

test("a draft stays in its page when another tab sends the older words", async () => {
  const small = smallStorage();
  const one = open();
  one.box.write("a", "Hel");
  small.isFull = true;
  one.box.write("a", "Hello");
  small.isFull = false;
  const two = open();
  await two.box.send("a");
  tell();
  assert.equal(one.box.draftOf("a"), "Hello");
  assert.equal(one.box.kept.value.messages.length, 1);
});

test("a newer answer of another tab wins over one that the storage did not take", async () => {
  const small = smallStorage();
  const slow = later();
  const one = open([slow.answer]);
  await say(one.box);
  await wait();
  small.isFull = true;
  slow.give(503);
  await wait();
  const { messages } = readKept();
  small.isFull = false;
  const read = messages.map((message) => Object.assign(message, { state: "read" }));
  localStorage.setItem(KEY, JSON.stringify({ messages: read }));
  tell();
  assert.equal(one.first()?.state, "read");
});

test("words that the storage did not take give no tab the seat", async () => {
  realLocks();
  const small = smallStorage();
  const one = open();
  const two = open();
  await say(one.box);
  await wait();
  tell();
  small.isFull = true;
  two.box.write("a", "Draft");
  tell();
  await wait(9_000);
  assert.deepEqual([one.asks.length, two.asks.length], [3, 0]);
});

test("a sign-out reaches a tab whose words the storage did not take", async () => {
  const small = smallStorage();
  small.isFull = true;
  const { box } = open();
  box.write("a", "One");
  vi.useRealTimers();
  const channel = new BroadcastChannel(KEY);
  // oxlint-disable-next-line unicorn/require-post-message-target-origin
  channel.postMessage(null);
  await vi.waitFor(() => assert.equal(box.draftOf("a"), ""));
  channel.close();
});

test.each([false, true])(
  "a Mac without the routes leaves the choice to the owner, reload: %s",
  async (isReload) => {
    const one = open([404, 404], [503, 404, 404]);
    await say(one.box);
    await wait();
    assert.equal(one.first()?.state, "sending");
    one.box.pause();
    const two = isReload ? open([404], [404, 404]) : one;
    two.box.resume("a");
    await wait(60_000);
    assert.equal(two.first()?.state, "unknown");
    assert.equal(one.sends.length + (isReload ? two.sends.length : 0), 1);
    await say(two.box, "More");
    await wait();
    assert.equal(two.box.draftOf("a"), "More");
    assert.equal(two.box.notices.value["a"], "This Mac cannot take messages yet");
  },
);

test("a 429 holds the questions of each tab, also after a reload", async () => {
  const one = open([], [429]);
  const two = open();
  two.box.pause();
  await say(one.box);
  await wait(3_000);
  one.box.pause();
  two.box.resume("a");
  const three = open();
  await wait(59_999);
  assert.deepEqual([one.asks.length, two.asks.length, three.asks.length], [1, 0, 0]);
  await wait(1);
  assert.deepEqual([two.asks.length, three.asks.length], [1, 1]);
});

test("a 429 in one tab holds the question that another tab has planned", async () => {
  const one = open([], [429]);
  const two = open();
  two.box.resume("b");
  await say(one.box);
  await wait(1_000);
  await say(two.box, "To b", "b");
  await wait(61_999);
  assert.deepEqual([one.asks.length, two.asks.length], [1, 0]);
  await wait(1);
  assert.equal(two.asks.length, 1);
});

test("a clock that was set back does not hold the questions", async () => {
  const one = open([], [429]);
  await say(one.box);
  await wait(3_000);
  one.box.pause();
  vi.setSystemTime(Date.now() - DAY_MS);
  const two = open();
  await wait();
  assert.equal(two.asks.length, 1);
});

test.each([undefined, "More"])(
  "two tabs that send at once keep to the room, new words: %s",
  async (more) => {
    const one = open();
    one.at.now = undefined;

    for (let count = 1; count < LIMITS.messages; count += 1) {
      // oxlint-disable-next-line no-await-in-loop
      await say(one.box);
    }

    const free = busyLock();
    const two = open();
    two.at.now = undefined;
    const first = say(one.box, "One");
    const second = say(two.box, "Two", "b");

    if (more !== undefined) {
      two.box.write("b", more);
    }

    free();
    assert.deepEqual(await Promise.all([first, second]), [true, false]);
    assert.equal(readKept().messages.length, LIMITS.messages);
    assert.equal(two.box.draftOf("b"), more === undefined ? "Two" : "Two\nMore");
    assert.equal(two.box.notices.value["b"], "Too many messages wait");
  },
);

test.each([true, false])("read history keeps 64 rows for attachments=%s", async (attached) => {
  const { box } = open();
  const messages = Array.from({ length: 65 }, (_, i) => ({
    id: crypto.randomUUID(),
    seat: "b",
    text: String(i),
    state: "read",
    at: 1,
    next: 0,
    tries: 0,
    again: false,
    waits: null,
    why: null,
    files: !attached
      ? undefined
      : [{ id: crypto.randomUUID(), name: "Pier.jpg", size: 1234, ready: true, video: false }],
  }));
  localStorage.setItem(KEY, JSON.stringify({ messages }));
  tell();
  await say(box);
  assert.equal(readKept().messages.length, 65);
  assert.equal(readKept().messages[0]?.text, "1");
});
