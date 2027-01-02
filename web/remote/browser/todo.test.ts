import { cutOff } from "#browser/looks.ts";
import { LOOKS, onPhone, settled, type Setting } from "#browser/phone.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { empty as emptyAgents, full as fullAgents } from "#test/agents/sample.ts";
import { empty as emptyMachine } from "#test/machine/sample.ts";
import { empty as emptyPrs } from "#test/prs/sample.ts";
import { empty as emptyTodo } from "#test/todo/sample.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page, Route } from "playwright-core";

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

function sseBody(todo: TodoSnapshot) {
  const events = {
    todo: { ...todo, captured_utc: NOW },
    agents: { ...fullAgents, captured_utc: NOW },
    prs: { ...emptyPrs, captured_utc: NOW },
    machine: { ...emptyMachine, captured_utc: NOW },
  };

  return Object.entries(events)
    .map(([name, data]) => `event: ${name}\ndata: ${JSON.stringify(data)}\n\n`)
    .join("");
}

const CONTRACT_SNAP: TodoSnapshot = {
  ...emptyTodo,
  rev: 10,
  questions: [QUESTION, WRITE_BACK],
  merges: [MERGE],
  later: [LATER_WAKE, LATER_HOLD],
};

async function routeStream(page: Page, getSnap: () => TodoSnapshot) {
  let count = 0;

  await page.route("**/api/stream", (route) => {
    count += 1;
    void route.fulfill({ contentType: "text/event-stream", body: sseBody(getSnap()) });
  });

  return () => count;
}

async function doubleTapAndArrive(page: Page) {
  await routeStream(page, () => CONTRACT_SNAP);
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

  await page.reload();
  const btn = page.locator(".todo-card:not([inert]) .todo-btn-pick");
  await btn.waitFor();
  await btn.click();
  await btn.click({ force: true });
  await page.locator(".todo-tick").waitFor();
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
  const onlyMergeAndWrite: TodoSnapshot = {
    ...emptyTodo,
    rev: 11,
    merges: [MERGE],
    questions: [WRITE_BACK],
  };
  await routeStream(page, () => onlyMergeAndWrite);
  const sent: Record<string, unknown>[] = [];

  await page.route("**/api/todo/answer", async (route) => {
    sent.push(JSON.parse(route.request().postData() ?? "{}") as Record<string, unknown>);
    await route.fulfill({ status: 200, json: { status: "queued" } });
  });

  await page.reload();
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

async function routeRetryConflict(page: Page) {
  const ids: string[] = [];
  let mode: "abort" | "conflict" = "abort";

  await page.route("**/api/todo/answer", async (route) => {
    const body = JSON.parse(route.request().postData() ?? "{}") as { request_id: string };
    ids.push(body.request_id);
    await (mode === "abort"
      ? route.abort("failed")
      : route.fulfill({ status: 409, json: { message: "This question changed. Open it again." } }));
  });

  return {
    ids,
    setConflict: () => {
      mode = "conflict";
    },
  };
}

async function lostReplyRetryAndConflict(page: Page) {
  let snap = CONTRACT_SNAP;
  const streamCount = await routeStream(page, () => snap);
  const { ids, setConflict } = await routeRetryConflict(page);

  await page.reload();
  await page.locator(".todo-card:not([inert]) .todo-btn").nth(1).click();
  const retryBtn = page.getByRole("button", { name: "Try again" });
  await retryBtn.waitFor();
  assert.equal(ids.length, 2);
  assert.equal(ids[0], ids[1]);
  const retryBox = await retryBtn.boundingBox();
  assert.ok(retryBox && retryBox.height >= 44, `retry button height ${retryBox?.height}`);

  setConflict();
  snap = { ...CONTRACT_SNAP, rev: 11, questions: [WRITE_BACK] };
  const beforeRefresh = streamCount();
  await retryBtn.click();
  await page.getByText("This question changed. Open it again.").waitFor();
  assert.ok(streamCount() > beforeRefresh, "409 must trigger stream refresh");
  assert.equal(ids[2], ids[0]);
}

async function laterAndQuietDot(page: Page) {
  const onlyLater: TodoSnapshot = { ...emptyTodo, rev: 12, later: [LATER_WAKE, LATER_HOLD] };
  await routeStream(page, () => onlyLater);
  const wakes: Record<string, unknown>[] = [];

  await page.route("**/api/todo/wake", async (route) => {
    wakes.push(JSON.parse(route.request().postData() ?? "{}") as Record<string, unknown>);
    await route.fulfill({ status: 200, json: { status: "awake" } });
  });

  await page.reload();
  await page.getByText("All answered").waitFor();
  assert.equal(await page.locator("nav .kit-alert-dot").count(), 0);
  await page.getByRole("button", { name: "2 for later" }).click();
  await page.getByText("Waits for the architect").waitFor();
  await page.getByRole("button", { name: /From 2027-01-04/ }).click();
  await page.getByText("Brought back").waitFor();
  assert.deepEqual(wakes, [{ id: LATER_WAKE.id, version: "v4" }]);
}

async function offlineDisablesButtons(page: Page) {
  await page.getByText("1 for later").waitFor();
  let sent = false;

  await page.route("**/api/stream", async (route) => {
    if (!sent) {
      sent = true;
      await route.fulfill({ contentType: "text/event-stream", body: sseBody(CONTRACT_SNAP) });
      return;
    }

    await route.abort("failed");
  });

  await page.reload();
  await page.locator(".todo-card:not([inert])").getByText(QUESTION.title).waitFor();
  await page
    .getByText("Offline — answers are off until your Mac reconnects.")
    .waitFor({ timeout: 10_000 });
  const disabled = await page
    .locator(".todo-card:not([inert]) .todo-btn")
    .evaluateAll((buttons) => buttons.every((b) => (b as HTMLButtonElement).disabled));
  assert.equal(disabled, true);
}

function scrollFrames() {
  const many = Array.from({ length: 10 }, (_, idx) => ({
    ...QUESTION,
    id: `w-item-${idx}`,
    title: `Question number ${idx} for scrolling`,
    answer: { ...QUESTION_ANSWER, version: `v-${idx}` },
  }));
  const first: TodoSnapshot = { ...emptyTodo, rev: 20, questions: many };
  const second: TodoSnapshot = { ...emptyTodo, rev: 21, questions: many.slice(2) };
  const other = [
    ["agents", { ...emptyAgents, captured_utc: NOW }],
    ["prs", { ...emptyPrs, captured_utc: NOW }],
    ["machine", { ...emptyMachine, captured_utc: NOW }],
  ]
    .map(([name, data]) => `event: ${name}\ndata: ${JSON.stringify(data)}\n\n`)
    .join("");

  return {
    firstBody: `event: todo\ndata: ${JSON.stringify({ ...first, captured_utc: NOW })}\n\n${other}`,
    secondBody: `event: todo\ndata: ${JSON.stringify({ ...second, captured_utc: NOW })}\n\n${other}`,
  };
}

async function externalRemovalNoJump(page: Page) {
  await page.getByText("1 for later").waitFor();
  const { firstBody, secondBody } = scrollFrames();
  const { promise: ready, resolve: sendSecond } = Promise.withResolvers<void>();
  let count = 0;

  await page.route("**/api/stream", async (route) => {
    count += 1;
    if (count === 1) {
      await route.fulfill({ contentType: "text/event-stream", body: firstBody });
      return;
    }

    await ready;
    await route.fulfill({ contentType: "text/event-stream", body: secondBody });
  });

  await page.setViewportSize({ width: 390, height: 420 });
  await page.reload();
  const target = page.locator('[data-move="w-item-6"]');
  await target.waitFor();
  await target.scrollIntoViewIfNeeded();
  const beforeBox = await target.boundingBox();
  assert.ok(beforeBox);

  sendSecond();
  await page.locator('[data-move="w-item-0"]').waitFor({ state: "detached", timeout: 10_000 });
  await settled(page);
  const afterBox = await target.boundingBox();
  assert.ok(afterBox);
  assert.ok(Math.abs(afterBox.y - beforeBox.y) <= 2, `jumped ${beforeBox.y} -> ${afterBox.y}`);
}

async function widthsTargetsAndCopy(page: Page) {
  await routeStream(page, () => CONTRACT_SNAP);
  await page.reload();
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

const CASES = [
  {
    name: "double tap sends once, shows sent immediately, and confirms arrival",
    run: doubleTapAndArrive,
  },
  {
    name: "merge names PR above button without Face ID and Write back sends text",
    run: mergeAndWriteBack,
  },
  {
    name: "lost reply retries with identical ID and 409 conflict refreshes",
    run: lostReplyRetryAndConflict,
    allow: /api\/todo\/answer|Failed to load resource|409/,
  },
  {
    name: "for later wakes awakeable items and stays quiet without a red dot",
    run: laterAndQuietDot,
  },
  {
    name: "offline keeps entries, disables buttons, and explains why",
    run: offlineDisablesButtons,
    allow: /api\/stream|Failed to load resource/,
  },
  {
    name: "external removal keeps scrolled row steady without jumping",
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

    for (const { name, run, allow } of CASES) {
      test(name, async () => {
        const faults = await onPhone(browser, base, run);
        assert.deepEqual(allow ? faults.filter((f) => !allow.test(f)) : faults, []);
      });
    }

    for (const colorScheme of ["light", "dark"] as const) {
      test(`320-430 px, 44 px targets, 200% text, device wording (${colorScheme})`, async () => {
        assert.deepEqual(
          await onPhone(browser, { ...base, colorScheme }, widthsTargetsAndCopy),
          [],
        );
      });
    }
  });
}
