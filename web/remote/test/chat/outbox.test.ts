import { forgetKept, KEY, LIMITS, readKept } from "#app/chat/draft.ts";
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
afterEach(() => void vi.useRealTimers());

const wait = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
const row = (id: string, more: Partial<ChatSent> = {}): ChatSent => ({
  id,
  state: "sent",
  waits: "wake",
  why: null,
  at_utc: 1,
  ...more,
});

/** Each send takes the next status; 200 stores the row, and "lost" stores it without an answer. */
function open(answers: (number | "lost" | "down")[] = []) {
  const rows = new Map<string, ChatSent>();
  const sends: ChatSend[] = [];
  const asks: string[][] = [];
  const at: { now?: Address | undefined } = { now: { lease: "l1", epoch: 1 } };

  function post(path: string, body: unknown) {
    if (path === "/api/chat/sent") {
      const { ids } = body as { ids: string[] };
      asks.push(ids);
      const list = ids.map((id) => rows.get(id) ?? row(id, { state: "unknown", waits: null }));

      return Promise.resolve(new Response(JSON.stringify(list)));
    }

    const send = body as ChatSend;
    sends.push(send);
    const answer = answers.shift() ?? 200;

    if (answer === 200 || answer === "lost") {
      rows.set(send.id, rows.get(send.id) ?? row(send.id));
    }

    if (typeof answer === "string") {
      return Promise.resolve(undefined);
    }

    return Promise.resolve(
      new Response(answer === 200 ? JSON.stringify(rows.get(send.id)) : null, { status: answer }),
    );
  }

  const box = new Outbox({ post, address: () => at.now });
  box.resume("a");

  return { box, rows, sends, asks, at, first: () => box.kept.value.messages[0] };
}

function say(box: Outbox, text = "Hello") {
  box.write("a", text);

  return box.send("a");
}

test("a message goes out once, trimmed, and its field is empty", async () => {
  const { box, sends, first } = open();
  say(box, " Hello\n");
  assert.equal(first()?.state, "sending");
  await wait();
  assert.equal(first()?.state, "sent");
  assert.equal(box.draftOf("a"), "");
  assert.deepEqual(sends, [
    { lease: "l1", epoch: 1, id: first()?.id, text: "Hello", again: false },
  ]);
  assert.match(first()?.id ?? "", /^[0-9a-f]{8}-[0-9a-f]{4}-4/);
});

test.each(["lost", 429, 503, 410, 409] as const)(
  "after %s the same id goes again",
  async (answer) => {
    const { box, sends, first } = open([answer, answer]);
    say(box);
    await wait(999);
    assert.equal(sends.length, 1);
    await wait(1);
    assert.equal(sends.length, 2);
    await wait(4_000);
    assert.equal(new Set(sends.map(({ id }) => id)).size, 1);
    assert.equal(sends.length, 3);
    assert.equal(first()?.state, "sent");
  },
);

test("after two retries the message is not sent, and the button sends the same id", async () => {
  const { box, sends, first } = open([503, 503, 503]);
  say(box);
  await wait(60_000);
  assert.equal(sends.length, 3);
  assert.equal(first()?.state, "not_sent");
  box.sendAgain(first()?.id ?? "");
  await wait();
  assert.equal(first()?.state, "sent");
  assert.equal(sends[3]?.id, sends[0]?.id);
  assert.equal(sends[3]?.again, false);
});

test("a message whose answers were lost turns out to be sent", async () => {
  const { box, first } = open(["lost", "lost", "lost"]);
  say(box);
  await wait(5_000);
  assert.equal(first()?.state, "not_sent");
  await wait(3_000);
  assert.equal(first()?.state, "sent");
});

test("an old choice waits for the next one", async () => {
  const { box, sends, at } = open([409]);
  say(box);
  at.now = { lease: "l2", epoch: 1 };
  await wait();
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
  [424, "Answer on the Mac"],
])("%s gives the words back with %s", async (status, notice) => {
  const { box, sends, first } = open([status]);
  say(box);
  box.write("a", "More");
  await wait(60_000);
  assert.equal(sends.length, 1);
  assert.equal(first(), undefined);
  assert.equal(box.draftOf("a"), "Hello\nMore");
  assert.equal(box.notices.value["a"], notice);
});

test("401 keeps message and draft over a reload, and the same id goes after the sign-in", async () => {
  const { box, sends } = open([401]);
  say(box);
  await wait();
  box.write("a", "Draft");
  box.reload();
  assert.equal(box.draftOf("a"), "Draft");
  const next = open();
  next.box.resume("a");
  await wait();
  assert.equal(next.sends[0]?.id, sends[0]?.id);
  assert.equal(next.sends.length, 1);
});

test("nothing stays after a sign-out", () => {
  const { box } = open([503]);
  say(box);
  box.write("a", "Draft");
  forgetKept();
  box.reload();
  assert.deepEqual(box.kept.value, { drafts: {}, messages: [] });
});

test("an id that the Mac does not know goes again", async () => {
  const { box, rows, sends, first } = open();
  say(box);
  await wait();
  rows.clear();
  await wait(3_000);
  assert.equal(sends.length, 2);
  assert.equal(sends[1]?.id, sends[0]?.id);
  assert.equal(first()?.state, "sent");
});

test("a late message goes again in a new round under its id", async () => {
  const { box, rows, sends, first } = open();
  say(box);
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
    say(box);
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
  say(box);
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
  say(box);
  await wait();
  box.pause();
  await wait(60_000);
  assert.equal(asks.length, 0);
});

/** What a browser tells the other tabs after a change. */
const tell = () => dispatchEvent(new StorageEvent("storage", { key: KEY }));

test("the last writer of two tabs keeps the draft, and no tab loses a message", async () => {
  const one = open();
  const two = open();
  say(one.box, "First");
  await wait();
  two.box.write("a", "Draft of two");
  say(two.box, "Second");
  two.box.write("a", "Draft of two");
  await wait();
  one.box.write("a", "Draft of one");
  const { drafts, messages } = readKept();
  assert.deepEqual(drafts, { a: "Draft of one" });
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

test("a message that two tabs send has one id, and its words come back once", async () => {
  const one = open([503, 404]);
  const two = open([404]);
  say(one.box);
  await wait();
  tell();
  two.box.resume("a");
  await wait(1_000);
  assert.deepEqual([one.sends.length, two.sends.length], [2, 1]);
  assert.equal(one.sends[1]?.id, two.sends[0]?.id);
  assert.deepEqual(readKept(), { drafts: { a: "Hello" }, messages: [] });
});

test("a tab that gives up leaves the answer of the other tab", async () => {
  const one = open([503, 503, 503]);
  const two = open();
  say(one.box);
  await wait(1_000);
  tell();
  two.box.resume("a");
  await wait(4_000);
  assert.equal(one.sends.length, 3);
  assert.equal(readKept().messages[0]?.state, "sent");
});

test("a sign-out in one tab leaves no words in the other", () => {
  const { box } = open();
  say(box);
  box.write("a", "Draft");
  forgetKept();
  tell();
  box.write("b", "New");
  assert.deepEqual(readKept(), { drafts: { b: "New" }, messages: [] });
});

test("a closed storage leaves the words in the page", async () => {
  vi.stubGlobal("localStorage", {
    getItem: () => null,
    setItem: () => {
      throw new Error("closed");
    },
  });
  const { box, first } = open();
  say(box);
  box.write("a", "Draft");
  await wait();
  vi.unstubAllGlobals();
  assert.equal(first()?.state, "sent");
  assert.equal(box.draftOf("a"), "Draft");
});

test("long words, and more messages than fit, stay in the field", async () => {
  const { box, at } = open();
  assert.equal(say(box, "é".repeat(LIMITS.bytes / 2 + 1)), false);
  assert.equal(box.notices.value["a"], "Too long");
  at.now = undefined;

  for (let count = 0; count < LIMITS.messages; count += 1) {
    assert.equal(say(box), true);
  }

  assert.equal(say(box), false);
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
  say(box);
  await wait();
  let changes = 0;
  watch(box.kept, () => (changes += 1), { deep: true, flush: "sync" });
  await wait(9_000);
  assert.equal(asks.length, 3);
  assert.equal(changes, 0);
});

test("typing leaves the messages as they are", async () => {
  const { box } = open();
  say(box);
  await wait();
  const { messages } = box.kept.value;
  box.write("a", "Draft");
  assert.equal(box.kept.value.messages, messages);
});
