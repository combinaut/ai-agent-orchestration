import { cutOff } from "#browser/looks.ts";
import { LOOKS, settled, type Setting } from "#browser/phone.ts";
import { serve } from "#browser/server.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { full as fullAgents } from "#test/agents/sample.ts";
import { empty as emptyMachine } from "#test/machine/sample.ts";
import { empty as emptyPrs } from "#test/prs/sample.ts";
import { empty as emptyTodo } from "#test/todo/sample.ts";
import assert from "node:assert/strict";
import { createServer, type ServerResponse } from "node:http";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page, Route } from "playwright-core";

const HEX32 = /^[0-9a-f]{32}$/;
const NOW = Math.floor(Date.now() / 1000);

const QUESTION_ANSWER = {
  version: "v1",
  why: "Most trips start later in the week.",
  choices: ["First free day", "Today"],
  pick: 1,
};

const QUESTION: TodoItem = {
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
  answer: QUESTION_ANSWER,
};

const MERGE: TodoItem = {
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
  answer: {
    version: "v2",
    why: "This fixes the missing-hours report.",
    choices: ["Yes", "Not now"],
    pick: 1,
    link: "https://github.com/combinaut/infra/pull/890",
  },
};

const WRITE_BACK: TodoItem = {
  id: "w-0011223344556679",
  owner: "Secrets",
  title: "Switch the variable?",
  text_on_mac: false,
  age: null,
  reminder_due: false,
  kind: { kind: "Question", data: { choices: [], in_pane: false, queued: false } },
  answer: { version: "v3", choices: [] },
};

const LATER_WAKE: TodoItem = {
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

const LATER_HOLD: TodoItem = {
  id: "w-0011223344556681",
  owner: "Lantern",
  title: "Held after chat reply",
  text_on_mac: false,
  age: null,
  reminder_due: false,
  kind: { kind: "Question", data: { choices: [], in_pane: false, queued: false } },
};

const CONTRACT_SNAP: TodoSnapshot = {
  ...emptyTodo,
  rev: 10,
  questions: [QUESTION, WRITE_BACK],
  merges: [MERGE],
  later: [LATER_WAKE, LATER_HOLD],
};

function sseFrame(name: string, data: unknown) {
  return `event: ${name}\ndata: ${JSON.stringify(data)}\n\n`;
}

function initialFrames(todo: TodoSnapshot) {
  return (
    sseFrame("agents", { ...fullAgents, captured_utc: NOW }) +
    sseFrame("prs", { ...emptyPrs, captured_utc: NOW }) +
    sseFrame("machine", { ...emptyMachine, captured_utc: NOW }) +
    sseFrame("todo", { ...todo, captured_utc: NOW })
  );
}

interface LiveFixture {
  url: string;
  streams: () => number;
  setSnap: (snap: TodoSnapshot) => void;
  push: (snap: TodoSnapshot) => void;
  goOffline: () => void;
  close: () => void;
}

interface FixtureState {
  snap: TodoSnapshot;
  offline: boolean;
  streams: number;
  open: Set<ServerResponse>;
}

async function handleReq(
  upstreamUrl: string,
  state: FixtureState,
  pair: { req: { url?: string; method?: string }; res: ServerResponse },
) {
  const { req, res } = pair;

  if (req.url === "/api/stream") {
    state.streams += 1;
    if (state.offline) {
      res.destroy();
      return;
    }
    res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-store" });
    res.write(initialFrames(state.snap));
    state.open.add(res);
    res.on("close", () => state.open.delete(res));
    return;
  }

  const r = await fetch(upstreamUrl + (req.url ?? "/"), { method: req.method });
  res.writeHead(r.status, Object.fromEntries(r.headers.entries()));
  res.end(Buffer.from(await r.arrayBuffer()));
}

function makeFixture(url: string, state: FixtureState, close: () => void): LiveFixture {
  return {
    url,
    streams: () => state.streams,
    setSnap: (next) => {
      state.snap = next;
    },
    push: (next) => {
      state.snap = next;
      const frame = sseFrame("todo", { ...next, captured_utc: NOW });
      state.open.forEach((client) => client.write(frame));
    },
    goOffline: () => {
      state.offline = true;
      state.open.forEach((client) => client.destroy());
    },
    close,
  };
}

async function startFixture(initial: TodoSnapshot): Promise<LiveFixture> {
  const upstream = await serve(true, "full");
  const state: FixtureState = { snap: initial, offline: false, streams: 0, open: new Set() };
  const server = createServer((req, res) => void handleReq(upstream.url, state, { req, res }));
  const { promise, resolve } = Promise.withResolvers<void>();
  server.listen(0, "127.0.0.1", resolve);
  await promise;
  const addr = server.address();
  if (!addr || typeof addr === "string") {
    throw new Error("no port");
  }

  return makeFixture(`http://127.0.0.1:${addr.port}`, state, () => {
    server.closeAllConnections();
    server.close();
    upstream.close();
  });
}

interface RunSpec {
  setting: Setting;
  initial: TodoSnapshot;
  visit: (page: Page, mac: LiveFixture) => Promise<void>;
}

async function runWithFixture(browser: Browser, { setting, initial, visit }: RunSpec) {
  const mac = await startFixture(initial);
  const context = await browser.newContext({
    userAgent: LOOKS[setting.look].userAgent,
    viewport: { width: setting.width, height: setting.height ?? 844 },
    deviceScaleFactor: 2,
    hasTouch: true,
    colorScheme: setting.colorScheme,
  });

  try {
    const page = await context.newPage();
    const faults: string[] = [];
    page.setDefaultTimeout(5_000);
    page.on("pageerror", (e) => faults.push(e.message));
    page.on("console", (m) => m.type() === "error" && faults.push(m.text()));
    await page.goto(mac.url);
    await visit(page, mac);
    return faults;
  } finally {
    await context.close();
    mac.close();
  }
}

async function doubleTapAndArrive(page: Page) {
  const bodies: Record<string, unknown>[] = [];
  const { promise: hold, resolve: release } = Promise.withResolvers<void>();

  await page.route("**/api/todo/answer", async (route: Route) => {
    const req = route.request();
    assert.equal(req.headers()["x-csrf"], "t");
    assert.match(req.headers()["content-type"] ?? "", /application\/json/);
    bodies.push(JSON.parse(req.postData() ?? "{}") as Record<string, unknown>);
    await hold;
    await route.fulfill({ status: 200, json: { status: "queued" } });
  });

  const btn = page.locator(".todo-card:not([inert]) .todo-btn-pick");
  await btn.waitFor();
  await btn.click();
  await btn.click({ force: true });
  await page.locator(".todo-tick").waitFor();
  assert.doesNotMatch(await btn.innerText(), /Sent/i);
  assert.equal(bodies.length, 1);
  assert.equal(bodies[0]?.id, QUESTION.id);
  assert.equal(bodies[0]?.version, "v1");
  assert.equal(bodies[0]?.choice, 1);
  assert.match(String(bodies[0]?.request_id), HEX32);

  release();
  await page.getByText("Sent to Travel").waitFor();
  await settled(page);
  assert.equal(await page.locator(`.todo-card[data-move="${QUESTION.id}"]`).count(), 0);
}

async function mergeAndWriteBack(page: Page) {
  const sent: Record<string, unknown>[] = [];

  await page.route("**/api/todo/answer", async (route) => {
    sent.push(JSON.parse(route.request().postData() ?? "{}") as Record<string, unknown>);
    await route.fulfill({ status: 200, json: { status: "queued" } });
  });

  await page.locator(".todo-card:not([inert])").getByText("Write back").click();
  await page.getByLabel("Your answer").fill("Please wait for staging.");
  await page.getByRole("button", { name: "Send" }).click();
  await page.getByText("Sent to Secrets").waitFor();
  await settled(page);
  assert.equal(sent[0]?.text, "Please wait for staging.");
  assert.equal("choice" in (sent[0] ?? {}), false);

  await page.locator(".todo-card:not([inert]) .todo-pr").getByText("combinaut/infra#890").waitFor();
  await page.locator(".todo-card:not([inert]) .todo-btn-pick").click();
  await page.getByText("Sent to Infrastructure").waitFor();
  assert.equal(sent[1]?.id, MERGE.id);
  assert.equal(sent[1]?.choice, 1);
  assert.equal(await page.getByText(/Face ID/i).count(), 0);
}

async function lostReplyRetryAndConflict(page: Page, mac: LiveFixture) {
  const ids: string[] = [];
  let mode: "abort" | "conflict" = "abort";

  await page.route("**/api/todo/answer", async (route) => {
    const body = JSON.parse(route.request().postData() ?? "{}") as { request_id: string };
    ids.push(body.request_id);
    await (mode === "abort"
      ? route.abort("failed")
      : route.fulfill({ status: 409, json: { message: "This question changed. Open it again." } }));
  });

  await page.locator(".todo-card:not([inert]) .todo-btn").nth(1).click();
  const retryBtn = page.getByRole("button", { name: "Try again" });
  await retryBtn.waitFor();
  assert.equal(ids.length, 2);
  assert.equal(ids[0], ids[1]);
  const retryBox = await retryBtn.boundingBox();
  assert.ok(retryBox && retryBox.height >= 44, `retry button height ${retryBox?.height}`);

  mode = "conflict";
  mac.setSnap({ ...CONTRACT_SNAP, rev: 11, questions: [WRITE_BACK] });
  const refreshed = page.waitForRequest("**/api/stream");
  await retryBtn.click();
  await Promise.all([refreshed, page.getByText("This question changed. Open it again.").waitFor()]);
  assert.equal(ids[2], ids[0]);
}

async function laterAndQuietDot(page: Page) {
  const wakes: Record<string, unknown>[] = [];

  await page.route("**/api/todo/wake", async (route) => {
    wakes.push(JSON.parse(route.request().postData() ?? "{}") as Record<string, unknown>);
    await route.fulfill({ status: 200, json: { status: "awake" } });
  });

  await page.getByText("All answered").waitFor();
  assert.equal(await page.locator("nav .kit-alert-dot").count(), 0);
  await page.getByRole("button", { name: "2 for later" }).click();
  await page.getByText("Waits for the architect").waitFor();
  await page.getByRole("button", { name: /From 2027-01-04/ }).click();
  await page.getByText("Brought back").waitFor();
  assert.deepEqual(wakes, [{ id: LATER_WAKE.id, version: "v4" }]);
}

async function offlineDisablesButtons(page: Page, mac: LiveFixture) {
  await page.locator(".todo-card:not([inert])").getByText(QUESTION.title).waitFor();
  mac.goOffline();
  await page
    .getByText("Offline — answers are off until your Mac reconnects.")
    .waitFor({ timeout: 10_000 });
  const disabled = await page
    .locator(".todo-card:not([inert]) .todo-btn")
    .evaluateAll((buttons) => buttons.every((b) => (b as HTMLButtonElement).disabled));
  assert.equal(disabled, true);
}

const MANY_QUESTIONS: TodoItem[] = Array.from({ length: 10 }, (_, idx) => ({
  ...QUESTION,
  id: `w-item-${idx}`,
  title: `Question number ${idx} for scrolling`,
  answer: { ...QUESTION_ANSWER, version: `v-${idx}` },
}));

async function externalRemovalNoJump(page: Page, mac: LiveFixture) {
  await page.setViewportSize({ width: 390, height: 420 });
  const target = page.locator('[data-move="w-item-6"]');
  await target.waitFor();
  await target.scrollIntoViewIfNeeded();
  const beforeBox = await target.boundingBox();
  assert.ok(beforeBox);

  mac.push({ ...emptyTodo, rev: 21, questions: MANY_QUESTIONS.slice(2) });
  await page.locator('[data-move="w-item-0"]').waitFor({ state: "detached" });
  await settled(page);
  const afterBox = await target.boundingBox();
  assert.ok(afterBox);
  assert.ok(Math.abs(afterBox.y - beforeBox.y) <= 2, `jumped ${beforeBox.y} -> ${afterBox.y}`);
}

const mid = (r: { top: number; height: number }) => r.top + r.height / 2;

async function checkRowAgeCentred(page: Page, label: string) {
  const boxes = await page.locator(".todo-item").evaluateAll((rows) =>
    rows.map((row) => {
      const box = (sel: string) => row.querySelector(sel)?.getBoundingClientRect().toJSON();
      return {
        btn: box("button"),
        end: box(".todo-row-end"),
        age: box(".todo-row-age"),
        go: box("svg"),
      };
    }),
  );
  const arrow = await page.locator(".todo-later-fold svg").boundingBox();
  assert.ok(arrow);
  assert.ok(boxes.length > 0, `${label}: no rows`);

  for (const { btn, end, age, go } of boxes) {
    assert.ok(btn && end && age && go, `${label}: missing part`);
    assert.deepEqual([go.width, go.height], [arrow.width, arrow.height]);
    assert.ok(Math.abs(mid(age) - mid(go)) <= 2, `${label}: age not aligned with arrow`);
    assert.ok(age.right <= go.left + 1, `${label}: age overlaps arrow`);
    assert.ok(Math.abs(mid(end) - mid(btn)) <= 2, `${label}: age+arrow not centred in row`);
  }
}

async function ageBesideArrowCentred(page: Page) {
  await page.locator(".todo-item").first().waitFor();

  for (const width of [320, 430]) {
    // oxlint-disable-next-line no-await-in-loop
    await page.setViewportSize({ width, height: 844 });
    // oxlint-disable-next-line no-await-in-loop
    assert.deepEqual(await cutOff(page), [], `cutoff at ${width}px`);
    // oxlint-disable-next-line no-await-in-loop
    await checkRowAgeCentred(page, `${width}px`);
  }

  await page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });
  assert.deepEqual(await cutOff(page), [], "cutoff at 200%");
  await checkRowAgeCentred(page, "200%");
}

async function widthsTargetsAndCopy(page: Page) {
  await page.locator(".todo-card:not([inert]) .todo-btn-pick").waitFor();

  for (const width of [320, 430]) {
    // oxlint-disable-next-line no-await-in-loop
    await page.setViewportSize({ width, height: 844 });
    // oxlint-disable-next-line no-await-in-loop
    assert.deepEqual(await cutOff(page), [], `cutoff at ${width}px`);
    // oxlint-disable-next-line no-await-in-loop
    const heights = await page
      .locator(".todo-card:not([inert]) .todo-btn")
      .evaluateAll((els) => els.map((el) => el.getBoundingClientRect().height));
    assert.ok(
      heights.length >= 2 && heights.every((h) => h >= 44),
      `heights at ${width}px: ${heights}`,
    );
  }

  await page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });
  assert.deepEqual(await cutOff(page), [], "cutoff at 200%");
  assert.doesNotMatch(await page.locator("main").innerText(), /\bphone\b/i);
}

const MERGE_AND_WRITE: TodoSnapshot = {
  ...emptyTodo,
  rev: 11,
  merges: [MERGE],
  questions: [WRITE_BACK],
};
const ONLY_LATER: TodoSnapshot = { ...emptyTodo, rev: 12, later: [LATER_WAKE, LATER_HOLD] };
const MANY_SNAP: TodoSnapshot = { ...emptyTodo, rev: 20, questions: MANY_QUESTIONS };

const MIXED_AGE_SNAP: TodoSnapshot = {
  ...emptyTodo,
  rev: 30,
  later: [LATER_WAKE],
  questions: [
    QUESTION,
    {
      ...WRITE_BACK,
      id: "w-old-q",
      title: "Which old export format can go when we ship?",
      age: "31 min",
    },
  ],
  merges: [{ ...MERGE, title: "Keep pinned walks at the top of the list", age: "12 min" }],
  stuck: [
    {
      id: "s-dock",
      owner: "Harbor",
      title: "dock-tests needs a login it does not have",
      text_on_mac: false,
      age: "22 min",
      reminder_due: false,
      kind: { kind: "Stuck", data: { reason: { kind: "Blocked" }, minutes: 22 } },
    },
  ],
};

const secondMerge: TodoItem = {
  ...MERGE,
  id: "w-0011223344556682",
  title: "Merge infra 891?",
  kind: {
    kind: "Merge",
    data: {
      pr_url: "https://github.com/combinaut/infra/pull/891",
      pr_label: "combinaut/infra#891",
    },
  },
  answer: {
    ...MERGE.answer,
    choices: ["Yes", "Not now"],
    version: "v5",
    link: "https://github.com/combinaut/infra/pull/891",
  },
};

async function repeatedTap(page: Page, reduced: boolean) {
  await page.emulateMedia({ reducedMotion: reduced ? "reduce" : "no-preference" });
  const ids: string[] = [];
  await page.route("**/api/todo/answer", async (route) => {
    ids.push(route.request().postDataJSON().id);
    await route.fulfill({ json: { status: "queued" } });
  });
  const button = page.locator(".todo-card:not([inert]) .todo-btn-pick");
  await page.locator(".todo-card .todo-btn-pick:enabled").waitFor();
  const box = await button.boundingBox();
  assert.ok(box);
  const tap = () => page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
  await tap();
  await page.getByText("combinaut/infra#891", { exact: true }).waitFor();
  await page.waitForTimeout(reduced ? 165 : 290);
  await tap();
  await page.locator(".todo-card:not([inert]) .todo-btn-pick:enabled").waitFor();
  assert.deepEqual(ids, [MERGE.id]);
  await button.click();
  await page.getByText("All answered").waitFor();
  assert.deepEqual(ids, [MERGE.id, secondMerge.id]);
}

async function spanningPress(page: Page, mac: LiveFixture) {
  const ids: string[] = [];
  await page.route("**/api/todo/answer", async (route) => {
    ids.push(route.request().postDataJSON().id);
    await route.fulfill({ json: { status: "queued" } });
  });
  const button = page.locator(".todo-card:not([inert]) .todo-btn-pick");
  await page.locator(".todo-card .todo-btn-pick:enabled").waitFor();
  await button.focus();
  await page.keyboard.down("Space");
  mac.push({
    ...emptyTodo,
    rev: 11,
    merges: [{ ...MERGE, answer: secondMerge.answer, title: "Changed question" }],
  });
  await page.getByText("Changed question").waitFor();
  await page.keyboard.up("Space");
  const box = await button.boundingBox();
  assert.ok(box);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.locator(".todo-card:not([inert]) .todo-btn-pick:enabled").waitFor();
  await page.mouse.up();
  await settled(page);
  assert.deepEqual(ids, []);
  await button.press("Enter");
  await page.getByText("All answered").waitFor();
  assert.deepEqual(ids, [MERGE.id]);
}

async function goneDuringRetry(page: Page, mac: LiveFixture) {
  await page.route("**/api/todo/answer", async (route) => {
    await route.abort();
    mac.push({ ...emptyTodo, rev: 11 });
  });
  await page.locator(".todo-card .todo-btn-pick").click();
  await page.getByText("All answered").waitFor();
  await page.waitForTimeout(550);
  assert.equal(await page.getByText("Sent to Travel").count(), 0);
}

async function draftUpdates(page: Page, mac: LiveFixture) {
  await page.locator(".todo-card-head").click();
  await page.getByText("Answer in your own words").click();
  const editor = page.getByLabel("Your answer");
  await editor.fill("Next week");
  mac.push({ ...CONTRACT_SNAP, rev: 11, questions: [{ ...QUESTION, age: "6 min" }] });
  await page.getByText("6 min", { exact: true }).first().waitFor();
  assert.equal(await editor.count(), 1);
  assert.equal(await editor.inputValue(), "Next week");
  mac.push({
    ...CONTRACT_SNAP,
    rev: 12,
    questions: [{ ...QUESTION, answer: { ...QUESTION_ANSWER, version: "v5" } }],
  });
  await page
    .getByText(/draft cleared/i)
    .first()
    .waitFor();
  assert.equal(await editor.count(), 0);
}

async function editRetry(page: Page) {
  const sent: { text: string; request_id: string }[] = [];
  await page.route("**/api/todo/answer", async (route) => {
    sent.push(route.request().postDataJSON());
    await route.fulfill(
      sent.length < 3 ? { status: 503, body: "" } : { json: { status: "queued" } },
    );
  });
  await page.getByText("Write back").click();
  const editor = page.getByLabel("Your answer");
  await editor.fill("Yes");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  const retry = page.getByRole("button", { name: "Try again" });
  await retry.click();
  await retry.waitFor();
  await editor.fill("No");
  await retry.click();
  await page.getByText("Sent to Secrets").waitFor();
  assert.deepEqual(sent[0], sent[1]);
  assert.equal(sent[2]?.text, "No");
  assert.notEqual(sent[1]?.request_id, sent[2]?.request_id);
}

const merges = Array.from({ length: 7 }, (_, i) => ({
  ...MERGE,
  id: `w-${890 + i}`,
  age: `${10 + i} min`,
  title: `Merge infra ${890 + i}?`,
  answer: { ...MERGE.answer, choices: ["Yes", "Not now"], version: `v${i}`, why: "Same reason." },
}));

async function middle(target: Locator) {
  const box = await target.boundingBox();
  assert.ok(box);
  return [box.x + box.width / 2, box.y + box.height / 2] as const;
}

async function rowToSheet(page: Page, gap: number) {
  const sent: string[] = [];
  await page.route("**/api/todo/answer", async (route) => {
    sent.push(route.request().postDataJSON().id);
    await route.fulfill({ json: { status: "queued" } });
  });
  const choice = page.locator(".kit-sheet .todo-btn-pick");
  await page.locator(".todo-item").first().tap();
  await settled(page);
  const point = await middle(choice);
  await page.getByRole("button", { name: "Close" }).tap();
  await choice.waitFor({ state: "detached" });
  const title = await page.evaluate(
    ([x, y]) =>
      document.elementFromPoint(x, y)?.closest(".todo-item")?.querySelector(".todo-row-title")
        ?.textContent,
    point,
  );
  const row = merges.find((item) => item.title === title);
  assert.ok(row);
  await page.touchscreen.tap(...point);
  await page.waitForTimeout(gap);
  await page.touchscreen.tap(...point);
  assert.deepEqual(sent, []);
  await page.locator(".kit-sheet .todo-btn-pick:enabled").waitFor();
  await page.touchscreen.tap(...point);
  await page.getByText("Sent to Infrastructure").waitFor();
  assert.deepEqual(sent, [row.id]);
}

async function typingDuringArrival(page: Page, mac: LiveFixture) {
  await page.locator(".todo-card-head").tap();
  await page.getByText("Answer in your own words").tap();
  const editor = page.getByLabel("Your answer");
  await editor.focus();
  await page.keyboard.type("please w");
  mac.push({
    ...emptyTodo,
    rev: 11,
    questions: [{ ...QUESTION, id: "new", title: "New question", age: "now" }, QUESTION],
  });
  await page.locator(".todo-card .todo-title").filter({ hasText: "New question" }).waitFor();
  await page.keyboard.type("ait for the staging run today", { delay: 30 });
  assert.equal(await editor.inputValue(), "please wait for the staging run today");
  assert.ok(await editor.evaluate((field) => field === document.activeElement));
}

async function reopenSheet(page: Page) {
  const head = page.locator(".todo-card-head");
  await head.tap();
  const ready = page.locator(".kit-sheet .todo-btn-pick:enabled");
  await ready.waitFor();
  await page.getByRole("button", { name: "Close" }).tap();
  await head.evaluate((button: HTMLButtonElement) => button.click());
  await page.locator(".kit-sheet:not([inert])").waitFor({ state: "attached" });
  assert.equal(await ready.count(), 0);
  assert.equal(
    await page
      .locator(".kit-sheet .todo-btn-pick")
      .evaluate((button) => getComputedStyle(button).opacity),
    "0.45",
  );
  await ready.waitFor();
}

async function slowClose(page: Page) {
  const { card, point } = await openOverCard(page, false);
  const sent: string[] = [];
  await page.route("**/api/todo/answer", async (route) => {
    sent.push(route.request().postDataJSON().id);
    await route.fulfill({ json: { status: "queued" } });
  });
  await page.getByRole("button", { name: "Close" }).tap();
  await page.locator(".kit-sheet-card").evaluate(async (cover) => {
    const [closing] = cover.getAnimations();
    if (!closing) {
      throw new Error("Missing closing animation");
    }
    closing.playbackRate = 0.25;
    await closing.finished;
  });
  assert.ok(await card.isDisabled());
  await page.touchscreen.tap(...point);
  await page.locator(".todo-card .todo-btn-pick:enabled").waitFor();
  assert.deepEqual(sent, []);
  await page.touchscreen.tap(...point);
  await page.getByText("Sent to Infrastructure").waitFor();
  assert.deepEqual(sent, [merges[0]?.id]);
}

async function interruptClose(page: Page) {
  const head = page.locator(".todo-card-head");
  const ready = page.locator(".kit-sheet .todo-btn-pick:enabled");
  await head.tap();
  await ready.waitFor();
  await page.getByRole("button", { name: "Close" }).tap();
  await page.waitForFunction(() =>
    document
      .querySelector(".kit-sheet-card")
      ?.getAnimations()
      .some((a) => Number(a.currentTime) > 0),
  );
  await head.evaluate((button: HTMLButtonElement) => button.click());
  await ready.waitFor();
  assert.ok(await page.locator(".todo-card .todo-btn-pick").isDisabled());
}

const tallMerge = {
  ...MERGE,
  title:
    "Merge infra 890? " +
    "This one has a long title that needs several lines on a phone. ".repeat(2),
  answer: {
    ...MERGE.answer,
    choices: ["Yes", "Not now"],
    version: "v2",
    why: "A long reason here. ".repeat(14),
  },
};

async function overlap(card: Locator, sheet: Locator) {
  const a = await card.boundingBox();
  const b = await sheet.boundingBox();
  assert.ok(a && b);
  const top = Math.max(a.y, b.y);
  const bottom = Math.min(a.y + a.height, b.y + b.height);
  assert.ok(bottom - top > 4, JSON.stringify({ a, b }));
  return [195, (top + bottom) / 2] as const;
}

async function openOverCard(page: Page, answer: boolean) {
  const card = page.locator(".todo-card:not([inert]) .todo-btn-pick");
  await page.locator(".todo-card .todo-btn-pick:enabled").waitFor();
  await page
    .locator(".todo-item")
    .nth(answer ? 0 : 2)
    .tap();
  const sheet = page.locator(".kit-sheet .todo-btn-pick:enabled");
  await sheet.waitFor();
  assert.ok(await card.isDisabled());
  const point = answer ? await overlap(card, sheet) : await middle(card);
  if (!answer) {
    assert.ok(
      await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.matches(".kit-veil"), point),
    );
  }
  return { point, card };
}

async function tapThrough(page: Page, gap: number, answer: boolean) {
  if (answer) {
    await page.setViewportSize({ width: 390, height: 700 });
  }
  const sent: string[] = [];
  await page.route("**/api/todo/answer", async (route) => {
    sent.push(route.request().postDataJSON().id);
    await route.fulfill({ json: { status: "queued" } });
  });
  const { point, card } = await openOverCard(page, answer);
  await page.touchscreen.tap(...point);
  await page.waitForTimeout(gap);
  await page.touchscreen.tap(...point);
  await page.locator(".kit-sheet[inert]").waitFor({ state: "attached" });
  assert.ok(await card.isDisabled());
  await page.locator(".todo-card .todo-btn-pick:enabled").waitFor();
  assert.deepEqual(sent, answer ? [secondMerge.id] : []);
  const response = page.waitForResponse("**/api/todo/answer");
  await page.touchscreen.tap(...(await middle(card)));
  await response;
  assert.deepEqual(sent, answer ? [secondMerge.id, MERGE.id] : [merges[0]?.id]);
}

async function dragClose(page: Page) {
  await page.locator(".todo-card-head").tap();
  await page.locator(".kit-sheet .todo-btn-pick:enabled").waitFor();
  await page.locator(".kit-grab").evaluate((grab) => {
    const touch = (name: string, y: number) =>
      grab.dispatchEvent(
        Object.assign(new Event(name, { bubbles: true, cancelable: true }), {
          touches: [{ clientY: y }],
        }),
      );
    const y = grab.getBoundingClientRect().top;
    touch("touchstart", y);
    touch("touchmove", y + 30);
    touch("touchmove", y + 250);
    touch("touchend", y + 250);
  });
  await page.locator(".kit-sheet[inert]").waitFor({ state: "attached" });
  await settled(page);
  assert.ok(await page.locator(".todo-card .todo-btn-pick").isDisabled());
  await page.locator(".todo-card .todo-btn-pick:enabled").waitFor();
}

async function pushedPage(page: Page) {
  const ready = page.locator(".todo-card .todo-btn-pick:enabled");
  await ready.waitFor();
  // To do opens sheets only.
  const setPush = (opened: boolean) =>
    page.locator("main").evaluate((main, on) => {
      const list = main.querySelector<HTMLElement>(":scope > .kit-under");
      const push = main.querySelector<HTMLElement>(".kit-push");
      if (!list || !push) {
        throw new Error("Missing page layers");
      }
      list.inert = on;
      list.classList.toggle("kit-covered", on);
      push.inert = !on;
      push.classList.toggle("kit-push-open", on);
    }, opened);
  await setPush(true);
  await settled(page);
  assert.equal(await ready.count(), 0);
  await setPush(false);
  await settled(page);
  assert.equal(await ready.count(), 0);
  await ready.waitFor();
}

async function offlineTyping(page: Page, mac: LiveFixture) {
  await page.locator(".todo-card-head").tap();
  await page.getByText("Answer in your own words").tap();
  const editor = page.getByLabel("Your answer");
  await editor.focus();
  await page.keyboard.type("please wait ");
  await page.locator(".kit-sheet button[type=submit]:enabled").waitFor();
  mac.goOffline();
  await page
    .locator(".kit-sheet")
    .getByText(/Offline — answers are off/)
    .waitFor({ timeout: 10000 });
  await page.keyboard.type("for staging today");
  assert.equal(await editor.inputValue(), "please wait for staging today");
  assert.ok(await editor.evaluate((field) => field === document.activeElement));
  assert.ok(await page.locator(".kit-sheet button[type=submit]").isDisabled());
}

async function wakeOnce(page: Page) {
  const sent: string[] = [];
  await page.route("**/api/todo/wake", async (route) => {
    sent.push(route.request().postDataJSON().id);
    await route.fulfill({ json: { status: "awake" } });
  });
  await page.getByRole("button", { name: "3 for later" }).tap();
  const ready = page.locator(".todo-later > button:enabled");
  await ready.first().waitFor();
  const point = await middle(ready.first());
  await page.touchscreen.tap(...point);
  await page.waitForTimeout(250);
  await page.touchscreen.tap(...point);
  const moved = page.locator(".todo-later > button").first();
  assert.equal(await moved.evaluate((button) => getComputedStyle(button).opacity), "0.45");
  await ready.first().waitFor();
  assert.deepEqual(sent, ["q-5"]);
  await page.touchscreen.tap(...point);
  await page.getByText("1 for later").waitFor();
  assert.deepEqual(sent, ["q-5", "q-6"]);
}

const CASES = [
  ...[80, 380, 420, 600, 700].map((gap) => ({
    name: `row to sheet at the same spot after ${gap} ms`,
    initial: { ...emptyTodo, merges },
    run: (page: Page) => rowToSheet(page, gap),
    allow: undefined,
  })),
  {
    name: "typing continues while the card behind the sheet changes",
    initial: { ...emptyTodo, rev: 10, questions: [QUESTION] },
    run: typingDuringArrival,
  },
  {
    name: "reopening the same sheet starts a fresh guard",
    initial: { ...emptyTodo, merges: [MERGE] },
    run: reopenSheet,
  },
  {
    name: "a four times slower close guards the card until the sheet settles",
    initial: { ...emptyTodo, merges },
    run: slowClose,
  },
  {
    name: "reopening during close keeps the covered card guarded",
    initial: { ...emptyTodo, merges: [MERGE] },
    run: interruptClose,
  },
  {
    name: "dragging the sheet closed guards the uncovered card",
    initial: { ...emptyTodo, merges: [MERGE] },
    run: dragClose,
  },
  ...[380, 420, 500, 600, 700, 900].flatMap((gap) =>
    [true, false].map((answer) => ({
      name: `two taps on the ${answer ? "sheet answer" : "veil"} over Yes at ${gap} ms`,
      initial: { ...emptyTodo, merges: answer ? [tallMerge, secondMerge] : merges },
      run: (page: Page) => tapThrough(page, gap, answer),
      allow: undefined,
    })),
  ),
  {
    name: "closing a pushed page guards the uncovered card",
    initial: { ...emptyTodo, merges: [MERGE] },
    run: pushedPage,
  },
  {
    name: "typing continues offline with Send disabled",
    initial: CONTRACT_SNAP,
    run: offlineTyping,
    allow: /api\/stream|Failed to load resource/,
  },
  {
    name: "a second tap misses the later row moving up",
    initial: {
      ...emptyTodo,
      merges: [MERGE],
      later: Array.from({ length: 3 }, (_, i) => ({
        ...LATER_WAKE,
        id: `q-${i + 5}`,
        title: `Question ${i + 5}?`,
      })),
    },
    run: wakeOnce,
  },
  {
    name: "keyboard and mouse presses spanning replacement stay inert",
    initial: { ...emptyTodo, rev: 10, merges: [MERGE] },
    run: spanningPress,
  },
  ...[true, false].map((reduced) => ({
    name: `same spot on consecutive merges, reduced motion ${reduced}`,
    initial: { ...emptyTodo, merges: [MERGE, secondMerge] },
    run: (page: Page) => repeatedTap(page, reduced),
    allow: undefined,
  })),
  {
    name: "removal during backoff does not confirm delivery",
    initial: CONTRACT_SNAP,
    run: goneDuringRetry,
    allow: /Failed to load resource|api\/todo/,
  },
  {
    name: "draft survives age updates and clears on version change",
    initial: CONTRACT_SNAP,
    run: draftUpdates,
  },
  {
    name: "retry uses the visible answer and keeps the ID only for unchanged text",
    initial: MERGE_AND_WRITE,
    run: editRetry,
    allow: /Failed to load resource|503/,
  },

  {
    name: "age stands beside arrow, on one line and centred in row at 320/430 px and 200%",
    initial: MIXED_AGE_SNAP,
    run: ageBesideArrowCentred,
  },
  {
    name: "double tap sends once, shows progress, and confirms arrival",
    initial: CONTRACT_SNAP,
    run: doubleTapAndArrive,
  },
  {
    name: "merge names PR above button without Face ID and Write back sends text",
    initial: MERGE_AND_WRITE,
    run: mergeAndWriteBack,
  },
  {
    name: "lost reply retries with identical ID and 409 conflict refreshes",
    initial: CONTRACT_SNAP,
    run: lostReplyRetryAndConflict,
    allow: /api\/todo\/answer|Failed to load resource|409/,
  },
  {
    name: "for later wakes awakeable items and stays quiet without a red dot",
    initial: ONLY_LATER,
    run: laterAndQuietDot,
  },
  {
    name: "offline keeps entries, disables buttons, and explains why",
    initial: CONTRACT_SNAP,
    run: offlineDisablesButtons,
    allow: /api\/stream|Failed to load resource/,
  },
  {
    name: "external removal keeps scrolled row steady without jumping",
    initial: MANY_SNAP,
    run: externalRemovalNoJump,
  },
];

for (const look of ["ios", "android"] as const) {
  describe(`${look}: To do answers`, () => {
    let browser: Browser;
    const base: Setting = { look, width: 390, colorScheme: "light", signedIn: true };

    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const { name, initial, run, allow } of CASES) {
      test(name, async () => {
        const faults = await runWithFixture(browser, { setting: base, initial, visit: run });
        assert.deepEqual(allow ? faults.filter((f) => !allow.test(f)) : faults, []);
      });
    }

    for (const colorScheme of ["light", "dark"] as const) {
      test(`320-430 px, 44 px targets, 200% text, device wording (${colorScheme})`, async () => {
        assert.deepEqual(
          await runWithFixture(browser, {
            setting: { ...base, colorScheme },
            initial: CONTRACT_SNAP,
            visit: widthsTargetsAndCopy,
          }),
          [],
        );
      });
    }
  });
}
