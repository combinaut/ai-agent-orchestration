import ChatSentView from "#app/chat/ChatSent.vue";
import { CANNOT_SEND, Outbox } from "#app/chat/outbox.ts";
import { mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";
// The Rust server test agreement.rs plays the same file.
import mac from "./mac.fixture.json";

const pages: Outbox[] = [];
beforeEach(() => {
  vi.useFakeTimers();
  localStorage.clear();
  vi.spyOn(crypto, "randomUUID").mockReturnValue(mac.send.id as ReturnType<Crypto["randomUUID"]>);
});
afterEach(() => {
  pages.splice(0).forEach((box) => box.pause());
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const json = (body: unknown) => new Response(JSON.stringify(body));

/** Each send takes the next answer. Every question finds the agent at work. */
function open(...answers: (Response | undefined)[]) {
  const sends: unknown[] = [];
  const post = async (path: string, body: unknown) => {
    if (path === "/api/chat/sent") {
      assert.deepEqual(body, mac.ask);

      return json([mac.working]);
    }

    assert.equal(path, "/api/chat/send");
    sends.push(body);

    return answers.shift();
  };
  const { lease, epoch } = mac.send;
  const box = new Outbox({ post, address: () => ({ lease, epoch }) });
  pages.push(box);
  box.resume("a");

  return { box, sends };
}

async function say(box: Outbox) {
  box.write("a", mac.send.text);
  await box.send("a");
  await vi.advanceTimersByTimeAsync(0);
}

function wordsOf(box: Outbox) {
  const message = box.kept.value.messages[0];
  assert.ok(message);

  return mount(ChatSentView, { props: { message } }).get("[role=status]").text();
}

test("the phone sends what the Mac takes, and shows an agent at work", async () => {
  const { box, sends } = open(json(mac.taken));
  await say(box);
  assert.deepEqual(sends, [mac.send]);
  assert.equal(wordsOf(box), "Sent");
  await vi.advanceTimersByTimeAsync(3_000);
  assert.equal(wordsOf(box), "Sent · agent is working");
});

test("the same message sent twice is one message", async () => {
  const { box, sends } = open(new Response(null, { status: 409 }), json(mac.working));
  await say(box);
  await vi.advanceTimersByTimeAsync(1_000);
  assert.deepEqual(sends, [mac.send, mac.send]);
  assert.equal(box.kept.value.messages.length, 1);
  assert.equal(wordsOf(box), "Sent · agent is working");
});

test("an agent without a route gives the words back", async () => {
  const { box } = open(new Response(null, { status: mac.no_route }));
  await say(box);
  assert.equal(box.draftOf("a"), mac.send.text);
  assert.equal(box.notices.value["a"], CANNOT_SEND);
});

test("a message from a signed-out phone stays and goes after the sign-in", async () => {
  const { box } = open(new Response(null, { status: mac.signed_out }));
  await say(box);
  assert.equal(wordsOf(box), "Sending…");
  box.pause();
  const next = open(json(mac.taken));
  await vi.advanceTimersByTimeAsync(3_000);
  assert.equal(next.sends.length, 0);
  assert.equal(wordsOf(next.box), "Sent · agent is working");
});
