import { Live } from "#app/live/Live.ts";
import { safeHttpsUrl } from "#app/todo/links.ts";
import { createTodo, type Todo } from "#app/todo/Todo.ts";
import TodoDetail from "#app/todo/TodoDetail.vue";
import TodoList from "#app/todo/TodoList.vue";
import { openCount, orderedOf } from "#app/todo/words.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { fakeStreams } from "#test/fakeStream.ts";
import { mountInApp } from "#test/inApp.ts";
import { empty, stuck } from "#test/todo/sample.ts";
import { full as fullAgents } from "#test/agents/sample.ts";
import { flushPromises } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";
import { h, ref } from "vue";

const HEX32 = /^[0-9a-f]{32}$/;
const HOSTILE = "<img src=x onerror=alert(1)>";

const asked: TodoItem = {
  id: "w-0011223344556677",
  owner: "Travel",
  title: "Which day opens first?",
  text_on_mac: false,
  age: "5 min",
  reminder_due: false,
  kind: {
    kind: "Question",
    data: { choices: ["First free day", "Today"], in_pane: false, queued: false },
  },
  answer: {
    version: "v1",
    why: "Most trips start later in the week.",
    choices: ["First free day", "Today"],
    pick: 1,
  },
};

const mergeAnswer = {
  version: "v2",
  why: "This fixes the missing-hours report.",
  choices: ["Yes", "Not now"],
  pick: 1,
  link: "https://github.com/combinaut/infra/pull/890",
};

const mergeItem: TodoItem = {
  id: "w-0011223344556678",
  owner: "Infrastructure",
  title: "Merge infra 890?",
  text_on_mac: false,
  age: "12 min",
  reminder_due: false,
  kind: {
    kind: "Merge",
    data: {
      pr_url: "https://github.com/combinaut/infra/pull/890",
      pr_label: "combinaut/infra#890",
    },
  },
  answer: mergeAnswer,
};

const writeBackOnly: TodoItem = {
  id: "w-0011223344556679",
  owner: "Secrets",
  title: "Switch the variable?",
  text_on_mac: false,
  age: null,
  reminder_due: false,
  kind: { kind: "Question", data: { choices: [], in_pane: false, queued: false } },
  answer: { version: "v3", choices: [] },
};

const laterAwakeable: TodoItem = {
  id: "w-0011223344556680",
  owner: "Travel",
  title: "Which day opens first?",
  text_on_mac: false,
  age: null,
  reminder_due: false,
  kind: { kind: "Question", data: { choices: ["Today"], in_pane: false, queued: false } },
  answer: {
    version: "v4",
    why: "Most trips start today.",
    choices: ["Today"],
    pick: 1,
    not_before: "2027-01-04",
  },
};

const laterChatHold: TodoItem = {
  id: "w-0011223344556681",
  owner: "Lantern",
  title: "Held in chat",
  text_on_mac: false,
  age: null,
  reminder_due: false,
  kind: { kind: "Question", data: { choices: [], in_pane: false, queued: false } },
};

const contractSnap: TodoSnapshot = {
  ...empty,
  rev: 3,
  questions: [asked],
  merges: [mergeItem],
  stuck: [stuck],
  later: [laterAwakeable, laterChatHold],
};

type PostReply = Response | Error | Promise<Response>;

function makeController(snapshot: TodoSnapshot, replies: PostReply[], paused = false) {
  const calls: { path: string; body: Record<string, unknown> }[] = [];
  const refreshed = vi.fn<() => void>();
  const data = ref<TodoSnapshot | undefined>(snapshot);
  const pause = ref(paused ? { text: "Offline", reload: false } : undefined);
  const todo = createTodo({
    data,
    paused: () => pause.value !== undefined,
    post: async (path, body) => {
      calls.push({ path, body: body as Record<string, unknown> });
      const next = replies.shift();
      if (!next) {
        throw new Error("unexpected post");
      }
      if (next instanceof Error) {
        throw next;
      }
      return next;
    },
    refresh: refreshed,
    retryDelayMs: () => 0,
  });

  return { todo, calls, refreshed, data, pause };
}

const okJson = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
const viewOf = (todo: Todo) => todo.view.value ?? empty;

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("choice tap shows progress, posts 1-based choice, prevents double tap, and removes on 200", async () => {
  const { promise: pendingPost, resolve: resolvePost } = Promise.withResolvers<Response>();
  const { todo, calls } = makeController(contractSnap, [pendingPost]);

  const first = todo.answerChoice(asked, 1);
  const second = todo.answerChoice(asked, 1);
  assert.equal(todo.pendingOf(asked.id)?.choice, 1);
  assert.equal(calls.length, 1);
  const body = calls[0]?.body ?? {};
  assert.equal(calls[0]?.path, "/api/todo/answer");
  assert.deepEqual(
    [body.id, body.version, body.choice, "text" in body],
    [asked.id, "v1", 1, false],
  );
  assert.match(String(body.request_id), HEX32);

  resolvePost(okJson({ status: "queued" }));
  await Promise.all([first, second]);

  assert.equal(todo.pendingOf(asked.id), undefined);
  assert.equal(todo.notice.value, "Sent to Travel");
  assert.equal(
    viewOf(todo).questions.some((item) => item.id === asked.id),
    false,
  );
});

test("free text validates 1-512 nonblank chars without NUL and posts text only", async () => {
  const { todo, calls } = makeController({ ...empty, questions: [writeBackOnly] }, [
    okJson({ status: "queued" }),
  ]);

  await todo.answerText(writeBackOnly, "   ");
  assert.equal(calls.length, 0);
  assert.match(todo.errorOf(writeBackOnly.id)?.message ?? "", /answer/i);

  await todo.answerText(writeBackOnly, "a".repeat(513));
  assert.equal(calls.length, 0);

  await todo.answerText(writeBackOnly, "  Please wait for staging.  ");
  assert.equal(calls.length, 1);
  assert.equal(calls[0]?.body.text, "Please wait for staging.");
  assert.equal("choice" in (calls[0]?.body ?? {}), false);
  assert.match(String(calls[0]?.body.request_id), HEX32);
  assert.equal(todo.notice.value, "Sent to Secrets");
});

test("lost reply retries once with identical body and ID, and Try again keeps the same ID", async () => {
  const { todo, calls } = makeController(contractSnap, [
    new TypeError("network lost"),
    new TypeError("still lost"),
    okJson({ status: "queued" }),
  ]);

  await todo.answerChoice(asked, 2);
  assert.equal(calls.length, 2);
  assert.deepEqual(calls[0]?.body, calls[1]?.body);
  assert.equal(todo.errorOf(asked.id)?.canRetry, true);
  assert.equal(
    viewOf(todo).questions.some((item) => item.id === asked.id),
    true,
  );

  await todo.retry(asked);
  assert.equal(calls.length, 3);
  assert.deepEqual(calls[0]?.body, calls[2]?.body);
  assert.equal(todo.errorOf(asked.id), undefined);
  assert.equal(
    viewOf(todo).questions.some((item) => item.id === asked.id),
    false,
  );
});

test("409 conflict refreshes stream and shows server message; empty error bodies stay calm", async () => {
  const { todo, refreshed } = makeController(contractSnap, [
    okJson({ message: "This question changed. Open it again." }, 409),
    new Response("", { status: 503 }),
  ]);

  await todo.answerChoice(asked, 1);
  assert.equal(refreshed.mock.calls.length, 1);
  assert.equal(todo.errorOf(asked.id)?.message, "This question changed. Open it again.");
  assert.equal(todo.errorOf(asked.id)?.canRetry, false);

  await todo.answerChoice(mergeItem, 1);
  assert.ok((todo.errorOf(mergeItem.id)?.message.length ?? 0) > 0);
  assert.equal(todo.errorOf(mergeItem.id)?.canRetry, true);
});

test("wake posts id and version only without request_id, and ignores chat hold without answer", async () => {
  const { todo, calls } = makeController(contractSnap, [okJson({ status: "awake" })]);

  await todo.wake(laterChatHold);
  assert.equal(calls.length, 0);

  await todo.wake(laterAwakeable);
  assert.equal(calls.length, 1);
  assert.equal(calls[0]?.path, "/api/todo/wake");
  assert.deepEqual(calls[0]?.body, { id: laterAwakeable.id, version: "v4" });
  assert.equal(
    viewOf(todo).later?.some((item) => item.id === laterAwakeable.id),
    false,
  );
});

test("offline or stale snapshot blocks answer and wake submissions", async () => {
  const { todo, calls } = makeController(contractSnap, [], true);
  await todo.answerChoice(asked, 1);
  await todo.wake(laterAwakeable);
  assert.equal(calls.length, 0);
});

test("later items do not count in openCount for the red dot", () => {
  assert.equal(openCount({ ...empty, later: [laterAwakeable] }), 0);
  assert.equal(openCount({ ...empty, questions: [asked] }), 1);
});

test("Live ignores older revisions on the stream", () => {
  const newest = fakeStreams();
  const live = new Live({
    check: vi.fn<() => Promise<unknown>>(() => Promise.resolve()),
    lock: vi.fn<() => void>(),
    post: vi.fn<(path: string, body: unknown) => Promise<Response>>(() =>
      Promise.resolve(okJson({})),
    ),
  });
  live.start();
  const stream = newest();
  stream.send("todo", { ...empty, rev: 5, questions: [asked] });
  assert.equal(live.data.todo.value?.rev, 5);
  stream.send("todo", { ...empty, rev: 4, questions: [] });
  assert.equal(live.data.todo.value?.rev, 5);
  assert.equal(live.data.todo.value?.questions.length, 1);
});

test("touch hold defers external snapshot update until pointer release", () => {
  const { todo, data } = makeController(contractSnap, []);
  todo.holdStart();
  data.value = { ...contractSnap, rev: 4, questions: [] };
  assert.equal(viewOf(todo).questions.length, 1);
  todo.holdEnd();
  assert.equal(viewOf(todo).questions.length, 0);
});

test("safeHttpsUrl allows only clean https URLs", () => {
  assert.equal(
    safeHttpsUrl("https://github.com/combinaut/infra/pull/890"),
    "https://github.com/combinaut/infra/pull/890",
  );
  assert.equal(safeHttpsUrl("http://example.com/a"), undefined);
  assert.equal(safeHttpsUrl("javascript:alert(1)"), undefined);
  assert.equal(safeHttpsUrl("https://user:pass@example.com/"), undefined);
});

test("first card renders who, title, why, big choice buttons with pick note, and folded later card", async () => {
  const { todo } = makeController(contractSnap, [okJson({ status: "queued" })]);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: false }));

  const card = list.find(".todo-card");
  assert.match(card.text(), /Travel asks.*5 min.*Which day opens first\?.*Most trips start later/s);
  const pickBtn = card.find(".todo-btn-pick");
  assert.match(pickBtn.text(), /First free day.*Travel would pick this/s);
  assert.match(list.text(), /2 for later/);

  await list.find(".todo-later-fold button").trigger("click");
  assert.match(list.text(), /Tap to bring back/);
  assert.match(list.text(), /Waits for the architect/);
});

test("merge card names the PR right above the answer buttons and sends without Face ID", async () => {
  vi.useFakeTimers();
  const { todo, calls } = makeController({ ...empty, merges: [mergeItem] }, [
    okJson({ status: "queued" }),
  ]);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: false }));

  const card = list.find(".todo-card");
  assert.match(card.text(), /combinaut\/infra#890/);
  await vi.advanceTimersByTimeAsync(650);
  await card.find(".todo-btn-pick").trigger("click");
  await flushPromises();

  assert.equal(calls.length, 1);
  assert.equal(calls[0]?.body.choice, 1);
  assert.doesNotMatch(list.text(), /Face ID/i);
});

test("offline keeps known entries, disables buttons, and shows one line saying why", () => {
  const { todo } = makeController(contractSnap, [], true);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: true }));

  assert.match(list.text(), /Which day opens first\?/);
  assert.match(list.text(), /offline/i);
  const buttons = list.findAll(".todo-btn");
  assert.ok(buttons.length >= 2);
  for (const button of buttons) {
    assert.notEqual(button.attributes("disabled"), undefined);
  }
});

test("clipped items never render answer buttons and unsafe links are not rendered", () => {
  const clipped: TodoItem = { ...asked, id: "w-clipped", text_on_mac: true, answer: undefined };
  const badLink: TodoItem = {
    ...mergeItem,
    id: "w-badlink",
    kind: { kind: "Merge", data: { pr_url: "javascript:alert(1)", pr_label: "bad#1" } },
    answer: { ...mergeAnswer, link: "javascript:alert(1)" },
  };
  const { todo } = makeController({ ...empty, questions: [clipped], merges: [badLink] }, []);
  const detailClipped = mountInApp(() =>
    h(TodoDetail, { list: viewOf(todo), item: clipped, todo, paused: false }),
  );
  assert.equal(detailClipped.findAll(".todo-btn").length, 0);

  const detailBad = mountInApp(() =>
    h(TodoDetail, { list: viewOf(todo), item: badLink, todo, paused: false }),
  );
  assert.equal(detailBad.find("a").exists(), false);
});

test("hostile HTML in why, choices, and error messages stays text", async () => {
  vi.useFakeTimers();
  const evil: TodoItem = {
    ...asked,
    owner: HOSTILE,
    title: HOSTILE,
    answer: { version: "v9", why: HOSTILE, choices: [HOSTILE], pick: 1 },
  };
  const { todo } = makeController({ ...empty, questions: [evil] }, [
    okJson({ message: HOSTILE }, 409),
  ]);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: false }));
  await vi.advanceTimersByTimeAsync(650);
  await list.find(".todo-btn-pick").trigger("click");
  await flushPromises();

  assert.equal(list.find("img").exists(), false);
  assert.ok(list.text().includes(HOSTILE));
});

test("hero is the newest open question and second card mixes questions, merges, and stuck newest first", () => {
  const snap: TodoSnapshot = {
    ...empty,
    questions: [
      { ...asked, id: "w-old", owner: "Meadow", title: "Old Q", age: "31 min" },
      { ...asked, id: "w-new", owner: "Lantern", title: "New Q", age: "5 min" },
    ],
    merges: [{ ...mergeItem, id: "w-m", owner: "Mica", title: "Merge M", age: "12 min" }],
    stuck: [{ ...stuck, id: "s-m", owner: "dock-tests", title: "Stuck S", age: "22 min" }],
  };

  assert.deepEqual(
    orderedOf(snap).map((i) => i.id),
    ["w-new", "w-m", "s-m", "w-old"],
  );
  const { todo } = makeController(snap, []);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: false }));
  assert.match(list.find(".todo-card").text(), /New Q/);
  const rows = list.findAll(".k-list .kit-row").map((row) => row.text());
  assert.match(rows[0] ?? "", /Merge M.*12 min/s);
  assert.match(rows[1] ?? "", /Stuck S.*22 min/s);
  assert.match(rows[2] ?? "", /Old Q.*31 min/s);
});

test("stuck row shows owner coloured square and '<name> is stuck' without red mark or reason suffix", () => {
  const stuckHarbor: TodoItem = {
    ...stuck,
    id: "s-harbor",
    owner: "Harbor",
    title: "Harbor needs a login",
    age: "22 min",
    kind: { kind: "Stuck", data: { reason: { kind: "Blocked" }, minutes: 22 } },
  };
  const snap: TodoSnapshot = { ...empty, stuck: [stuckHarbor] };
  const list = mountInApp(() => h(TodoList, { list: snap, agents: fullAgents, paused: false }));
  const row = list.find(".k-list .kit-row");

  assert.equal(row.find(".kit-dot").exists(), true);
  assert.equal(row.find(".kit-mark").exists(), false);
  assert.match(row.text(), /Harbor is stuck/);
  assert.doesNotMatch(row.text(), /Blocked|Waiting/);
});

test("four answers can be in flight and capacity returns after completion", async () => {
  const questions = Array.from({ length: 8 }, (_, i) => ({ ...asked, id: String(i) }));
  const post = Promise.withResolvers<Response>();
  const { todo, calls } = makeController({ ...empty, questions }, Array(8).fill(post.promise));
  const sends = questions.map((item) => todo.answerChoice(item, 1));
  assert.equal(calls.length, 4);
  post.resolve(okJson({ status: "queued" }));
  await Promise.all(sends);
  const fifth = questions[4];
  assert.ok(fifth);
  await todo.answerChoice(fifth, 1);
  assert.equal(calls.length, 5);
});

test("clear discards a late acceptance", async () => {
  const post = Promise.withResolvers<Response>();
  const { todo } = makeController(contractSnap, [post.promise]);
  const sending = todo.answerChoice(asked, 1);
  todo.clear();
  post.resolve(okJson({ status: "queued" }));
  await sending;
  assert.equal(todo.notice.value, "");
  assert.equal(viewOf(todo).questions.length, 1);
});

test("disconnect blocks writes during the notice delay", async () => {
  const newest = fakeStreams();
  const post = vi.fn<() => Promise<Response>>(async () => okJson({ status: "queued" }));
  const live = new Live({ check: async () => true, lock: vi.fn<() => void>(), post });
  live.start();
  newest().send("todo", contractSnap);
  newest().fail();
  await live.todo.answerChoice(asked, 1);
  live.clear();
  assert.equal(post.mock.calls.length, 0);
});

test("a paused connection stops a lost reply retry", async () => {
  const { todo, calls, pause } = makeController(contractSnap, [new Error(), okJson({})]);
  const sending = todo.answerChoice(asked, 1);
  pause.value = { text: "Offline", reload: false };
  await sending;
  assert.equal(calls.length, 1);
});

test("an old version cannot send or retry", async () => {
  const { todo, calls, data } = makeController(contractSnap, [new Error(), okJson({})]);
  const sending = todo.answerChoice(asked, 1);
  data.value = {
    ...contractSnap,
    questions: [{ ...asked, answer: { version: "v5", choices: ["Yes"] } }],
  };
  await sending;
  assert.equal(todo.notice.value, "");
  await todo.answerChoice(asked, 1);
  assert.equal(calls.length, 1);
});

test("a removed question clears its draft and tells the owner", () => {
  const { todo, data } = makeController(contractSnap, []);
  todo.editor(asked).input("Next week");
  data.value = empty;
  todo.reconcile(empty);
  assert.equal(todo.editor(asked).draft, "");
  assert.match(todo.notice.value, /draft cleared/i);
});

test("a new card dims its answers for 600 ms after the first frame", async () => {
  vi.useFakeTimers();
  const { todo } = makeController(contractSnap, []);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: false }));
  const button = () => list.get(".todo-btn-pick").element as HTMLButtonElement;
  const first = button();
  vi.advanceTimersToNextFrame();
  await vi.advanceTimersByTimeAsync(599);
  assert.equal(button().disabled, true);
  await vi.advanceTimersByTimeAsync(1);
  assert.equal(button().disabled, false);
  assert.equal(button() === first, false);
});

test("a lost answer removed during backoff has no receipt", async () => {
  const { todo, calls, data } = makeController(contractSnap, [new Error()]);
  const sending = todo.answerChoice(asked, 1);
  data.value = empty;
  todo.reconcile(empty);
  await sending;
  assert.equal(calls.length, 1);
  assert.equal(todo.notice.value, "");
});

test("unchanged text retries keep the request ID and edited text gets a new one", async () => {
  const { todo, calls } = makeController(contractSnap, [
    okJson({}, 503),
    okJson({}, 503),
    okJson({}),
  ]);
  await todo.answerText(asked, "Yes");
  await todo.retry(asked);
  todo.editor(asked).input("No");
  await todo.retry(asked);
  assert.deepEqual(calls[0]?.body, calls[1]?.body);
  assert.equal(calls[2]?.body.text, "No");
  assert.notEqual(calls[2]?.body.request_id, calls[1]?.body.request_id);
});

test("a failed choice cannot be retried over a visible own-words answer", async () => {
  vi.useFakeTimers();
  const { todo } = makeController(contractSnap, [okJson({}, 503)]);
  const detail = mountInApp(() => h(TodoDetail, { list: viewOf(todo), item: asked, todo }));
  await vi.advanceTimersByTimeAsync(650);
  await detail.find(".todo-btn-pick").trigger("click");
  await flushPromises();
  assert.equal(detail.find(".todo-retry").exists(), true);
  await detail.find(".todo-own").trigger("click");
  await detail.find("textarea").setValue("No");
  assert.equal(detail.find(".todo-retry").exists(), false);
});

function dispatchClick(button: Element) {
  button.removeAttribute("disabled");
  button.dispatchEvent(new MouseEvent("click", { bubbles: true }));
}

test("a dispatched click cannot answer a guarded question", () => {
  const { todo, calls } = makeController(contractSnap, [okJson({})]);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: false }));
  dispatchClick(list.get(".todo-btn-pick").element);
  assert.equal(calls.length, 0);
});

test("a guarded form refuses submission and keeps its draft", async () => {
  const { todo, calls } = makeController(contractSnap, [okJson({})]);
  const detail = mountInApp(() => h(TodoDetail, { list: viewOf(todo), item: asked, todo }));
  await detail.get(".todo-own").trigger("click");
  await detail.get("textarea").setValue("Tomorrow");
  await detail.get("form").trigger("submit");
  assert.equal(calls.length, 0);
  assert.equal(todo.editor(asked).draft, "Tomorrow");
});

test("a guarded retry refuses a dispatched click", async () => {
  const { todo, calls } = makeController(contractSnap, [okJson({}, 503), okJson({})]);
  await todo.answerChoice(asked, 1);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: false }));
  dispatchClick(list.get(".todo-retry").element);
  assert.equal(calls.length, 1);
});

test("a guarded later row refuses a dispatched click", async () => {
  const { todo, calls } = makeController(contractSnap, [okJson({})]);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: false }));
  await list.get(".todo-later-fold button").trigger("click");
  dispatchClick(list.get(".todo-later button").element);
  assert.equal(calls.length, 0);
});

test("a guarded later retry refuses a dispatched click", async () => {
  const { todo, calls } = makeController(contractSnap, [okJson({}, 503), okJson({})]);
  await todo.wake(laterAwakeable);
  const list = mountInApp(() => h(TodoList, { list: viewOf(todo), todo, paused: false }));
  await list.get(".todo-later-fold button").trigger("click");
  dispatchClick(list.get(".todo-retry").element);
  assert.equal(calls.length, 1);
});
