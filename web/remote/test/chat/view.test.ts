import type { ChatPage } from "#app/types/ChatPage.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import { full } from "#test/agents/sample.ts";
import { eventOf, item, pageOf } from "#test/chat/sample.ts";
import { json, signedIn } from "#test/fakeMac.ts";
import { openApp } from "#test/openApp.ts";
import { enableAutoUnmount, flushPromises } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
afterEach(() => vi.unstubAllGlobals());

const WORKER_ROW = 2;
const accepted = () => new Response(null, { status: 204 });

/** Opens the worker tide on a phone or beside the list. */
async function openChat(wide = false) {
  history.replaceState(null, "", "/agents");
  const { app, mac, newest } = await openApp(
    {
      "/api/session": [signedIn()],
      "/api/chat": [accepted(), accepted(), accepted()],
      "/api/chat/earlier": [json(eventOf(pageOf([item("old", "Command")])))],
    },
    { wide },
  );
  newest().send("agents", full);
  newest().sendText("chat-lease", "lease-1");
  await flushPromises();
  await app.findAll(".kit-row button")[WORKER_ROW]?.trigger("click");
  await flushPromises();

  async function show(items: ChatItem[], more: Partial<ChatPage> = {}) {
    newest().send("chat", eventOf(pageOf(items, more)));
    await flushPromises();
  }

  return { app, mac, newest, show, chat: () => app.find(".chat") };
}

test.for([false, true])("a tap on an agent opens its conversation, wide: %s", async (wide) => {
  const { mac, show, chat } = await openChat(wide);
  assert.deepEqual(mac.sent("/api/chat")[0]?.body, {
    lease: "lease-1",
    epoch: 1,
    agent: "work-1",
  });
  assert.match(chat().text(), /Opening…/);

  await show([item("a", "Owner", "Please look"), item("b", "Agent", "I look **now**")]);
  assert.equal(chat().find(".chat-mine").text(), "You:Please look");
  assert.equal(chat().find(".chat-agent").text(), "tide:I look now");
  assert.equal(chat().find("[role=status]").text(), "Testing…");
});

test("steps wait behind one line that opens to each of them", async () => {
  const { show, chat } = await openChat();
  await show([
    item("a", "Command", "npm test", "1"),
    item("b", "Output", "  2 passed\n  0 failed", "1"),
    item("c", "Diff", "@@ -1 +1 @@\n-old\n+new", "2"),
  ]);
  const line = chat().find(".chat-fold");
  assert.match(line.text(), /^Ran 1 command, 1 change/);
  assert.match(line.text(), /1 lines? added, 1 lines? removed/);
  assert.equal(line.attributes("aria-expanded"), "false");
  assert.equal(chat().findAll("pre").length, 0);

  await line.trigger("click");
  assert.equal(line.attributes("aria-expanded"), "true");
  const steps = chat().findAll("pre");
  assert.deepEqual(
    steps.map((step) => [step.attributes("aria-label"), step.element.textContent]),
    [
      ["Command", "npm test"],
      ["Output", "  2 passed\n  0 failed"],
      ["Changes", "@@ -1 +1 @@-old+new"],
    ],
  );
});

test("an open run stays open when earlier steps join it", async () => {
  const { show, chat } = await openChat();
  await show([item("a", "Command")], { before: "p0" });
  await chat().find(".chat-fold").trigger("click");
  await chat().find(".chat-earlier").trigger("click");
  await flushPromises();

  assert.equal(chat().find(".chat-fold").text(), "Ran 2 commands");
  assert.equal(chat().findAll("pre").length, 2);
  assert.equal(chat().find(".chat-earlier").exists(), false);
});

test("gaps, handovers, questions and unknown senders carry their name", async () => {
  const { show, chat } = await openChat();
  await show([
    item("a", "Gap", "No picture."),
    item("b", "Handover", "Session two."),
    item("c", "Question", "Which one?"),
    item("d", "Unknown", "Hello"),
  ]);
  const text = chat().text();

  for (const words of [
    /Gap\s*No picture\./,
    /Handover\s*Session two\./,
    /Question\s*Which one\?/,
    /Unknown sender\s*Hello/,
  ]) {
    assert.match(text, words);
  }
});

test("markup of the Mac stays text in every kind of item", async () => {
  const { show, chat } = await openChat();
  const evil = '<img src=x onerror="alert(1)"> [a](javascript:alert(1)) http://a.example';
  await show(
    (["Owner", "Agent", "Gap", "Command", "Agent", "Output", "Agent", "Diff"] as const).map(
      (kind, at) => item(`${at}`, kind, evil),
    ),
    { status: evil },
  );

  for (const fold of chat().findAll(".chat-fold")) {
    // oxlint-disable-next-line no-await-in-loop
    await fold.trigger("click");
  }

  assert.equal(chat().findAll("img, a").length, 0);
  assert.equal(chat().text().split("<img").length - 1, 9);
});

test("an https address is a link with its whole address", async () => {
  const { show, chat } = await openChat();
  await show([item("a", "Agent", "See https://example.org/checks/42.")]);
  const link = chat().find("a");

  assert.equal(link.text(), "https://example.org/checks/42");
  assert.equal(link.attributes("href"), link.text());
  assert.equal(link.attributes("rel"), "noopener noreferrer");
});

test("the page has nothing to write with", async () => {
  const { app, show } = await openChat();
  await show([item("a", "Question", "Which one?")]);

  assert.equal(app.findAll(".kit-push input, .kit-push textarea").length, 0);
  assert.doesNotMatch(app.find(".kit-push").text(), /stop|send|interrupt/i);
});

test.for([false, true])("the menu opens the facts of the agent, wide: %s", async (wide) => {
  const { app } = await openChat(wide);
  await app.find(".chat-more").trigger("click");
  const sheet = app.find("[role=dialog]");

  assert.equal(sheet.attributes("inert"), undefined);
  assert.match(
    sheet.text(),
    /tide.*Worker of Harbor.*Waiting for a date picker choice.*Waiting for answer.*Codex · gpt-5\.4/s,
  );
  await sheet.find("button[aria-label=Close]").trigger("click");
  assert.notEqual(sheet.attributes("inert"), undefined);
  assert.equal(app.find(".chat").exists(), true);
});

test("going back stops watching", async () => {
  const { app, mac } = await openChat();
  await app.find(".kit-push-back").trigger("click");
  await flushPromises();

  assert.deepEqual(mac.sent("/api/chat").at(-1)?.body, { lease: "lease-1", epoch: 2, agent: null });
});

const lastAgent = (mac: Awaited<ReturnType<typeof openChat>>["mac"]) =>
  Reflect.get(Object(mac.sent("/api/chat").at(-1)?.body), "agent");
const without = { ...full, groups: [], others: [] };
const line = (chat: ReturnType<Awaited<ReturnType<typeof openChat>>["chat"]>) =>
  chat.find(".chat-now").text();

test.for([false, true])("an agent that is gone leaves its words, wide: %s", async (wide) => {
  const { app, mac, newest, show, chat } = await openChat(wide);
  await show([item("a", "Agent", "My last words")], { before: "p0" });
  newest().send("agents", without);
  await flushPromises();

  assert.match(chat().text(), /My last words/);
  assert.equal(line(chat()), "This agent is no longer in the list.");
  assert.equal(chat().find(".chat-earlier").exists(), false);
  assert.ok(chat().classes("kit-stale"));
  assert.equal(lastAgent(mac), null);

  await app.find(".chat-more").trigger("click");
  const facts = app.find("[role=dialog]");
  assert.match(facts.text(), /tide.*no longer in the list/s);
  assert.doesNotMatch(facts.text(), /Updated/);
});

test("an agent that comes back is watched again", async () => {
  const { mac, newest, show, chat } = await openChat();
  await show([item("a")]);
  newest().send("agents", without);
  await flushPromises();
  newest().send("agents", full);
  await vi.waitFor(() => assert.equal(mac.sent("/api/chat").length, 3), 3_000);
  assert.equal(lastAgent(mac), "work-1");
  assert.doesNotMatch(chat().text(), /no longer/);
});

test("a list that the Mac cannot read does not call the agent gone", async () => {
  const { newest, show, chat } = await openChat();
  await show([item("a")]);
  newest().send("agents", { ...without, status: { kind: "Unavailable", data: { since_utc: 1 } } });
  await flushPromises();
  assert.equal(line(chat()), "The Mac cannot see its agents now.");
});

test("a damaged event is named and the words stay", async () => {
  const { newest, show, chat } = await openChat();
  await show([item("a", "Agent", "Good words")]);
  newest().sendText("chat", "{");
  await flushPromises();
  assert.match(chat().text(), /Good words/);
  assert.equal(line(chat()), "The Mac sent data that cannot be read.");
  assert.ok(chat().classes("kit-stale"));
});

test("a sign-out takes the words away", async () => {
  const { app, newest, show } = await openChat();
  await show([item("a", "Agent", "Secret words")]);
  newest().send("locked");
  await flushPromises();
  assert.equal(app.find(".chat").exists(), false);
  assert.doesNotMatch(app.html(), /Secret words/);
});

test("a new session under the same name says so", async () => {
  const { show, chat } = await openChat();
  await show([item("a", "Agent", "First session")]);
  await show([item("h", "Handover", "Another session."), item("b")], { generation: "g2" });
  assert.match(chat().text(), /Handover\s*Another session\./);
  assert.doesNotMatch(chat().text(), /First session/);
});
