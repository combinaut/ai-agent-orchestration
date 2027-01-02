import { Chat } from "#app/live/Chat.ts";
import type { ChatEvent } from "#app/types/ChatEvent.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import { full, harbor, scout, tide } from "#test/agents/sample.ts";
import { eventOf, item, pageOf } from "#test/chat/sample.ts";
import { json, signedIn } from "#test/fakeMac.ts";
import { openApp } from "#test/openApp.ts";
import { enableAutoUnmount, flushPromises, type VueWrapper } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const WORKER_ROW = 2;
const accepted = () => new Response(null, { status: 204 });

/** Gives the page a height, as on a real screen. */
async function fill(app: VueWrapper) {
  const page = app.find(".kit-push .k-page");
  Object.defineProperty(page.element, "clientHeight", { value: 800 });
  await page.trigger("scroll");
  await vi.waitFor(() => assert.notEqual(app.find(".chat-top").text(), "Loading…"));
}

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

  async function tell(event: Partial<ChatEvent>, items = [item("a", "Agent", "My last words")]) {
    newest().send("chat", eventOf(pageOf(items, { before: "p0" }), event));
    await flushPromises();
  }

  return { app, mac, newest, show, tell, chat: () => app.find(".chat") };
}

test.for([false, true])("a tap on an agent opens its conversation, wide: %s", async (wide) => {
  const { mac, show, chat } = await openChat(wide);
  assert.deepEqual(mac.sent("/api/chat")[0]?.body, {
    lease: "lease-1",
    epoch: 1,
    agent: "work-1",
    seat: "seat-work-1",
  });
  assert.match(chat().text(), /Loading…/);

  await show([item("a", "Owner", "Please look"), item("b", "Agent", "I look **now**")]);
  assert.equal(chat().find(".chat-mine").text(), "You:Please look");
  assert.equal(chat().find(".chat-agent").text(), "tide:I look now");
  assert.equal(chat().find(".chat-now [role=status]").text(), "Testing…");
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
  const { app, show, chat } = await openChat();
  await show([item("a", "Command")], { before: "p0" });
  await chat().find(".chat-fold").trigger("click");
  await fill(app);

  assert.equal(chat().find(".chat-fold").text(), "Ran 2 commands");
  assert.equal(chat().findAll("pre").length, 2);
  assert.equal(chat().find(".chat-top").text(), "The conversation starts here.");
});

test("an event is one closed line that opens to its plain text", async () => {
  const { show, chat } = await openChat();
  await show([item("a", "Event", "Monitor event: feed\n**MERGED** https://example.org/1")]);
  const line = chat().find(".chat-fold");
  assert.equal(line.text(), "Monitor event: feed");
  assert.equal(line.attributes("aria-expanded"), "false");
  assert.doesNotMatch(chat().text(), /MERGED/);

  await line.trigger("click");
  assert.equal(line.attributes("aria-expanded"), "true");
  assert.equal(line.text(), "1 message");
  assert.equal(chat().find(".chat-event-title").text(), "Monitor event: feed");
  assert.equal(chat().find(".chat-event-body").text(), "**MERGED** https://example.org/1");
  assert.equal(chat().findAll(".chat-event a, .chat-event strong").length, 0);

  await line.trigger("click");
  assert.equal(line.text(), "Monitor event: feed");
});

test("an open run of events stays open when a new one comes", async () => {
  const { show, chat } = await openChat();
  const first = item("a", "Event", "First\none");
  await show([first]);
  await chat().find(".chat-fold").trigger("click");
  await show([first, item("b", "Event", "Second\ntwo")]);

  assert.equal(chat().findAll(".chat-fold").length, 1);
  assert.equal(chat().find(".chat-fold").text(), "2 messages");
  assert.deepEqual(
    chat()
      .findAll(".chat-event")
      .map((event) => event.text()),
    ["Firstone", "Secondtwo"],
  );
});

test.for(["Event", "Command"] as const)(
  "an open run of kind %s stays open after its first parts have left",
  async (kind) => {
    const { show, chat } = await openChat();
    const from = (start: number, count: number) =>
      Array.from({ length: count }, (_, at) => item(`n${start + at}`, kind));
    await show(from(0, 24), { before: "p0" });
    await chat().find(".chat-fold").trigger("click");

    for (let start = 22; start <= 1_034; start += 22) {
      // oxlint-disable-next-line no-await-in-loop
      await show(from(start, 24), { before: `p${start}` });
    }

    assert.equal(chat().find("[data-item=n23]").exists(), false);
    assert.equal(chat().find(".chat-fold").attributes("aria-expanded"), "true");
    await chat().find(".chat-fold").trigger("click");
    assert.equal(chat().find(".chat-fold").attributes("aria-expanded"), "false");
  },
);

test("a gap shows its words without a label", async () => {
  const { app, newest } = await openChat();
  newest().send("chat", eventOf(pageOf([item("a", "Gap", "A picture is not shown.")])));
  await flushPromises();
  const line = app.find("[data-item=a]");
  assert.equal(line.text(), "A picture is not shown.");
  assert.ok(line.classes("chat-between"));
});

test("handovers, questions and messages of unknown origin carry their name", async () => {
  const { show, chat } = await openChat();
  await show([
    item("b", "Handover", "Session two."),
    item("c", "Question", "Which one?"),
    item("d", "Unknown", "Hello"),
  ]);
  const text = chat().text();

  for (const words of [/Handover\s*Session two\./, /Question\s*Which one\?/, /Message\s*Hello/]) {
    assert.match(text, words);
  }
});

test("markup of the Mac stays text in every kind of item", async () => {
  const { show, chat } = await openChat();
  const evil = '<img src=x onerror="alert(1)"> [a](javascript:alert(1)) http://a.example';
  await show(
    (
      ["Owner", "Agent", "Gap", "Command", "Agent", "Output", "Agent", "Diff", "Event"] as const
    ).map((kind, at) => item(`${at}`, kind, evil)),
    { status: evil },
  );

  for (const fold of chat().findAll(".chat-fold")) {
    // oxlint-disable-next-line no-await-in-loop
    await fold.trigger("click");
  }

  assert.equal(chat().findAll("img, a").length, 0);
  assert.equal(chat().text().split("<img").length - 1, 10);
});

test("an https address is a link with its whole address", async () => {
  const { show, chat } = await openChat();
  await show([item("a", "Agent", "See https://example.org/checks/42.")]);
  const link = chat().find("a");

  assert.equal(link.text(), "https://example.org/checks/42");
  assert.equal(link.attributes("href"), link.text());
  assert.equal(link.attributes("rel"), "noopener noreferrer");
});

test("the bar names the AI and leaves the role to the facts", async () => {
  const { app } = await openChat();
  assert.equal(app.find(".kit-push .kit-bar-sub").text(), "Codex · gpt-5.4");
  await app.find(".kit-push-back").trigger("click");
  await app.findAll(".kit-row button")[0]?.trigger("click");
  await flushPromises();
  assert.equal(app.find(".kit-push h2").text(), "Coordinator");
  assert.equal(app.find(".kit-push .kit-bar-sub").text(), "Claude · opus-4-6");
});

test("a message stands below the last words until it is read", async () => {
  const { app, show } = await openChat();
  await show([item("a")]);
  await app.find(".chat-say textarea").setValue("Hello");
  await app.find(".chat-say").trigger("submit");
  await show([item("a"), item("b")]);

  assert.match(app.find(".chat-sent").text(), /Hello.*Sending…/s);
  assert.ok(app.find("[data-item=a] + .chat-sent").exists());
  assert.doesNotMatch(app.find(".kit-push").text(), /stop|interrupt/i);
});

test("one line stands for the box while the agent gets no messages", async () => {
  const { app, tell } = await openChat();
  const line = () => app.find(".chat-say [role=status]");
  await tell({});
  await app.find(".chat-say textarea").setValue("Half a tho");
  const { element } = line();
  await tell({ can_send: false });
  assert.equal(app.find(".chat-say textarea").exists(), false);
  assert.equal(app.find(".chat-say button").exists(), false);
  assert.equal(line().text(), "This agent can't get messages from this app yet.");
  assert.equal(line().element, element);
  await tell({ can_send: true });
  assert.equal(line().text(), "");
  const field = app.find<HTMLTextAreaElement>(".chat-say textarea");
  assert.equal(field.element.value, "Half a tho");
});

test("words that are still composed stay when the field goes away", async () => {
  const { app, tell } = await openChat();
  await tell({});
  const area = () => app.find<HTMLTextAreaElement>(".chat-say textarea");
  await area().trigger("compositionstart");
  area().element.value = "Half a thought";
  await area().trigger("input");
  await tell({ can_send: false });
  await tell({ can_send: true });
  assert.equal(area().element.value, "Half a thought");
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
  const { app, mac, newest, tell, chat } = await openChat(wide);
  await tell({});
  newest().send("agents", without);
  await tell({ row: null });

  assert.match(chat().text(), /My last words/);
  assert.equal(line(chat()), "This agent is no longer in the list.");
  assert.equal(chat().find(".chat-earlier").exists(), false);
  assert.ok(chat().classes("kit-stale"));
  assert.equal(lastAgent(mac), "work-1");

  await app.find(".chat-more").trigger("click");
  const facts = app.find("[role=dialog]");
  assert.match(facts.text(), /tide.*no longer in the list/s);
  assert.doesNotMatch(facts.text(), /Updated/);
});

test("an agent that comes back loses the mark", async () => {
  const { mac, newest, tell, chat } = await openChat();
  await tell({});
  newest().send("agents", without);
  await tell({ row: null });
  newest().send("agents", full);
  await tell({});
  assert.equal(mac.sent("/api/chat").length, 1);
  assert.doesNotMatch(chat().text(), /no longer/);
});

const next = { ...tide, id: "work-9", name: "tide two" };
const replaced = {
  ...full,
  groups: [{ band: 3, architect: harbor, workers: [next, scout] }],
};
const handover = [item("h", "Handover", "Another session."), item("b")];

test.for([false, true])("the page goes on with the successor, wide: %s", async (wide) => {
  const { app, mac, newest, tell, chat } = await openChat(wide);
  await tell({});
  const before = chat().element;

  newest().send("agents", replaced);
  await flushPromises();
  assert.doesNotMatch(app.text(), /no longer in the list/);
  assert.equal(chat().classes("kit-stale"), false);

  await tell({ row: "work-9" }, handover);
  assert.match(chat().text(), /Handover\s*Another session\./);
  assert.match(app.find(wide ? "section h2" : ".kit-push").text(), /tide two/);
  assert.doesNotMatch(app.text(), /no longer in the list/);
  assert.ok(chat().element === before, "the page is built anew");
  assert.equal(mac.sent("/api/chat").length, 1);

  await app.find(".chat-more").trigger("click");
  assert.match(app.find("[role=dialog]").text(), /tide two/);
});

test("a successor that the list does not have yet is not called gone", async () => {
  const { app, newest, tell, chat } = await openChat();
  await tell({});
  await tell({ row: "work-9" }, handover);
  assert.doesNotMatch(app.text(), /no longer in the list/);
  assert.match(app.find(".kit-push").text(), /tide/);

  newest().send("agents", replaced);
  await flushPromises();
  assert.match(app.find(".kit-push").text(), /tide two/);
  assert.equal(chat().classes("kit-stale"), false);
});

test("a successor that comes after the agent was gone is followed", async () => {
  const { app, newest, tell, chat } = await openChat();
  await tell({});
  newest().send("agents", without);
  await tell({ row: null });
  assert.equal(line(chat()), "This agent is no longer in the list.");

  newest().send("agents", replaced);
  await tell({ row: "work-9" }, handover);
  assert.match(app.find(".kit-push").text(), /tide two/);
  assert.doesNotMatch(app.text(), /no longer in the list/);
});

test.for([false, true])("a successor is asked for after an absence, wide: %s", async (wide) => {
  const { app, mac, newest, tell, chat } = await openChat(wide);
  await tell({});
  newest().sendText("chat-lease", "lease-2");
  newest().send("agents", replaced);
  await flushPromises();
  assert.doesNotMatch(app.text(), /no longer in the list/);
  await vi.waitFor(() => assert.equal(mac.sent("/api/chat").length, 2), 2_000);
  assert.deepEqual(mac.sent("/api/chat")[1]?.body, {
    lease: "lease-2",
    epoch: 1,
    agent: "work-1",
    seat: "seat-work-1",
  });

  await tell({ lease: "lease-2", row: "work-9" }, handover);
  assert.match(app.find(wide ? "section h2" : ".kit-push").text(), /tide two/);
  assert.match(chat().text(), /Handover\s*Another session\./);
});

test.for([
  ["two agents in the seat", { ...replaced, others: [{ ...next, id: "work-10" }] }],
  ["a list that is not whole", { ...replaced, omitted: 1 }],
  ["another seat", { ...replaced, groups: [{ band: 3, architect: harbor, workers: [scout] }] }],
] as const)("%s names no successor", async ([, list]) => {
  const { newest, tell, chat } = await openChat();
  await tell({});
  newest().sendText("chat-lease", "lease-2");
  newest().send("agents", list);
  await flushPromises();
  await vi.waitFor(() => assert.equal(line(chat()), "This agent is no longer in the list."), 2_000);

  newest().send("agents", replaced);
  await flushPromises();
  assert.notEqual(line(chat()), "This agent is no longer in the list.");
});

test("a row that left the list is gone when the Mac no longer tells of it", async () => {
  const { newest, tell, chat } = await openChat();
  await tell({});
  newest().send("agents", without);
  newest().sendText("chat", "{");
  await flushPromises();
  assert.equal(line(chat()), "This agent is no longer in the list.");
});

test("a list that the Mac cannot read does not call the agent gone", async () => {
  const { newest, show, chat } = await openChat();
  await show([item("a")]);
  newest().send("agents", { ...without, status: { kind: "Unavailable", data: { since_utc: 1 } } });
  await flushPromises();
  assert.equal(line(chat()), "The Mac cannot see its agents now.");
});

test("a list that can be read again ends the trouble", async () => {
  const { mac, newest, tell } = await openChat();
  await tell({});
  const again = vi.spyOn(Chat.prototype, "again");
  const away = { kind: "Unavailable", data: { since_utc: 1 } } as const;
  vi.spyOn(Chat.prototype, "recover");
  newest().send("agents", { ...full, status: away });
  await flushPromises();
  assert.equal(vi.mocked(Chat.prototype.recover).mock.calls.length, 0);
  newest().send("agents", replaced);
  await flushPromises();
  assert.equal(vi.mocked(Chat.prototype.recover).mock.calls.length, 1);
  assert.equal(again.mock.calls.length, 0);
  assert.equal(mac.sent("/api/chat").length, 1);
});

test("a new list with the same agent asks for nothing again", async () => {
  const { mac, newest, tell } = await openChat();
  const relist = async () => {
    newest().send("agents", structuredClone(full));
    await flushPromises();
  };
  await tell({});
  await relist();
  assert.equal(mac.sent("/api/chat").length, 1);

  newest().sendText("chat", "{");
  await relist();
  await new Promise((done) => setTimeout(done, 1_200));
  assert.equal(mac.sent("/api/chat").length, 1);
});

test("a conversation whose log is not read yet loads", async () => {
  const { show, chat } = await openChat();
  await show([], { status: "Waiting for verified history", generation: "" });
  assert.equal(line(chat()), "Loading…");
  assert.equal(chat().find(".chat-now .chat-wait").attributes("aria-hidden"), "true");
  assert.equal(chat().find(".chat-now .sr-only").text(), "Loading…");
});

test("a stream that is lost before the first words ends the loading", async () => {
  const { app, newest, show, chat } = await openChat();
  await show([]);
  newest().fail(0);
  await flushPromises();
  assert.equal(line(chat()), "Testing…");
  await new Promise((done) => setTimeout(done, 1_100));
  assert.match(app.find(".kit-push .kit-bar-state").text(), /^Reconnecting…/);
  assert.equal(line(chat()), "");
  assert.ok(chat().find(".chat-wait").exists());

  newest().send("agents", full);
  newest().sendText("chat-lease", "lease-2");
  await flushPromises();
  assert.equal(line(chat()), "Connecting…");
});

test("Back and the same agent again shows no old words", async () => {
  const { app, show, chat } = await openChat();
  await show([item("a", "Agent", "Old words")]);
  await app.find(".kit-push-back").trigger("click");
  await new Promise((done) => setTimeout(done, 900));
  assert.equal(chat().exists(), false);

  await app.findAll(".kit-row button")[WORKER_ROW]?.trigger("click");
  await flushPromises();
  assert.equal(line(chat()), "Loading…");
  assert.doesNotMatch(chat().text(), /Old words/);
});

test("a tab change keeps the words", async () => {
  const { app, show, chat } = await openChat();
  await show([item("a", "Agent", "Kept words")]);
  await app.findAll("nav button")[0]?.trigger("click");
  await flushPromises();
  assert.equal(chat().exists(), false);

  await app.findAll("nav button")[1]?.trigger("click");
  await flushPromises();
  assert.match(chat().text(), /Kept words/);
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
