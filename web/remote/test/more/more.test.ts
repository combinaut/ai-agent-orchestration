import { machineProblem, machineSummary, safetyProblem, safetySummary } from "#app/more/words.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import { json, signedIn } from "#test/fakeMac.ts";
import { FakeStream } from "#test/fakeStream.ts";
import { claudeUsage, empty as emptyMachine, full as fullMachine } from "#test/machine/sample.ts";
import { openApp } from "#test/openApp.ts";
import { full as fullSafety, fullLog, unreadableLog } from "#test/safety/sample.ts";
import { enableAutoUnmount, flushPromises } from "@vue/test-utils";
import { fakeWaits } from "#test/waits.ts";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
afterEach(() => vi.restoreAllMocks());

const healthyMachine: MachineSnapshot = { ...emptyMachine, usage: [claudeUsage] };

async function click(el?: { trigger: (name: string) => Promise<void> }) {
  assert.ok(el);
  await el.trigger("click");
  await flushPromises();
}

test("machineProblem detects live and failed problems, never stale or paused data", () => {
  assert.equal(machineProblem(undefined, false), false);
  assert.equal(machineProblem(healthyMachine, false), false);
  assert.equal(machineProblem(fullMachine, false), true);
  assert.equal(
    machineProblem({ ...healthyMachine, watchers: { kind: "Stale", data: ["prs"] } }, false),
    true,
  );
  assert.equal(machineProblem({ ...healthyMachine, failures: [["Usage", 10]] }, false), true);

  const unavailable: MachineSnapshot = {
    ...emptyMachine,
    status: { kind: "Unavailable", data: { since_utc: 10 } },
  };
  const stale: MachineSnapshot = {
    ...fullMachine,
    status: { kind: "Stale", data: { last_ok_utc: 10 } },
    failures: [["Usage", 10]],
    watchers: { kind: "Stale", data: ["prs"] },
  };

  assert.equal(machineProblem(unavailable, false), true);
  assert.equal(machineProblem(stale, false), false);
  assert.equal(machineProblem(fullMachine, true), false);
  assert.equal(machineProblem(unavailable, true), false);
});

test("safetyProblem detects failed, full log, and unreadable log", () => {
  assert.equal(safetyProblem({ kind: "Loading" }, false), false);
  assert.equal(safetyProblem({ kind: "Loaded", data: fullSafety }, false), false);
  assert.equal(safetyProblem({ kind: "Failed" }, false), true);
  assert.equal(safetyProblem({ kind: "Loaded", data: fullLog }, false), true);
  assert.equal(safetyProblem({ kind: "Loaded", data: unreadableLog }, false), true);
  assert.equal(safetyProblem({ kind: "Loaded", data: fullLog }, true), false);
  assert.equal(safetyProblem({ kind: "Failed" }, true), false);
});

test("summaries reflect live problems, failures, and normal states", () => {
  const unavailable: MachineSnapshot = {
    ...emptyMachine,
    status: { kind: "Unavailable", data: { since_utc: 10 } },
  };

  assert.equal(machineSummary(healthyMachine, false), "AI usage, Mac health, watchers");
  assert.equal(machineSummary(fullMachine, false), "Load over its limit, Gemini near its limit");
  assert.equal(machineSummary(fullMachine, true), "AI usage, Mac health, watchers");
  assert.equal(machineSummary(unavailable, false), "Machine data unavailable");
  assert.equal(
    safetySummary({ kind: "Loaded", data: fullSafety }, false),
    "Devices, session, activity log",
  );
  assert.equal(safetySummary({ kind: "Loaded", data: fullLog }, false), "The log is full");
  assert.equal(safetySummary({ kind: "Failed" }, false), "Safety data unavailable");
});

const labelledSession = () =>
  json({
    signed_in: true,
    csrf: "t-in",
    seconds_left: 300,
    device: "phone",
    version: "orch 1.9.0 (test 14c)",
  });

test("narrow shows four tabs with More navigating to Machine, Safety and back", async () => {
  history.replaceState(null, "", "/");
  const { app, newest } = await openApp(
    {
      "/api/session": [labelledSession()],
      "/api/safety": [json(fullSafety)],
    },
    { wide: false },
  );
  newest().send("machine", healthyMachine);
  await flushPromises();

  assert.deepEqual(
    app.findAll("nav button").map((button) => button.text()),
    ["To do", "Agents", "PRs", "More"],
  );
  await click(app.findAll("nav button")[3]);
  assert.match(app.text(), /Machine.*Safety/s);
  assert.match(app.text(), /orch 1\.9\.0 \(test 14c\) on your Mac/);

  await click(app.findAll(".kit-row button")[0]);
  assert.equal(location.pathname, "/machine");
  assert.equal(app.findAll("nav button")[3]?.attributes("aria-current"), "page");

  await click(app.find("button.kit-push-back"));
  await click(app.findAll(".kit-row button")[1]);
  assert.equal(location.pathname, "/safety");
  assert.equal(app.find("button.kit-push-back").exists(), true);
});

test("wide sidebar keeps all five tabs open without More", async () => {
  history.replaceState(null, "", "/");
  const { app } = await openApp({ "/api/session": [signedIn()] }, { wide: true });

  assert.deepEqual(
    app.findAll("nav button").map((button) => button.text()),
    ["To do", "Agents", "PRs", "Machine", "Safety"],
  );
});

test("More tab mark tracks live, stale, paused, and unavailable Machine data", async () => {
  history.replaceState(null, "", "/");
  const { app, newest } = await openApp({ "/api/session": [signedIn()] }, { wide: false });
  const hasMark = () => app.find("nav .kit-alert-dot").exists();

  newest().send("machine", healthyMachine);
  await flushPromises();
  assert.equal(hasMark(), false);

  newest().send("machine", fullMachine);
  await flushPromises();
  assert.equal(hasMark(), true);

  newest().send("machine", {
    ...fullMachine,
    status: { kind: "Stale", data: { last_ok_utc: 100 } },
  });
  await flushPromises();
  assert.equal(hasMark(), false);

  newest().send("machine", {
    ...emptyMachine,
    status: { kind: "Unavailable", data: { since_utc: 100 } },
  });
  await flushPromises();
  assert.equal(hasMark(), true);

  newest().fail(FakeStream.CONNECTING);
  await flushPromises();
  assert.equal(hasMark(), true);
});

test("More tab mark tracks failed, problem, and recovered Safety data", async () => {
  history.replaceState(null, "", "/");
  const { app, newest } = await openApp(
    {
      "/api/session": [signedIn(), signedIn()],
      "/api/safety": [json(null, 503), json(fullLog), json(fullSafety)],
    },
    { wide: false },
  );
  const hasMark = () => app.find("nav .kit-alert-dot").exists();
  newest().send("machine", healthyMachine);
  await flushPromises();

  await click(app.findAll("nav button")[3]);
  await click(app.findAll(".kit-row button")[1]);
  assert.equal(hasMark(), true);

  await click(app.findAll("button").find((button) => button.text().includes("Try again")));
  assert.equal(hasMark(), true);

  await click(app.find("button.kit-push-back"));
  await click(app.findAll(".kit-row button")[1]);
  assert.equal(hasMark(), false);
});

async function show(state: DocumentVisibilityState) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  document.dispatchEvent(new Event("visibilitychange"));
  await flushPromises();
}

test("More names no problem from old data after a return, and its mark keeps the last known one", async () => {
  const wait = fakeWaits();
  history.replaceState(null, "", "/");
  const { app, newest } = await openApp(
    { "/api/session": [signedIn(), signedIn()], "/api/safety": [json(fullLog)] },
    { wide: false },
  );
  const marks = () => app.findAll("nav .kit-alert-dot, .kit-warn-text").length;
  newest().send("machine", fullMachine);
  await flushPromises();
  await click(app.findAll("nav button")[3]);
  await click(app.findAll(".kit-row button")[1]);
  await click(app.find("button.kit-push-back"));
  assert.equal(marks(), 3);
  assert.match(app.text(), /Load over its limit.*The log is full/s);

  await show("hidden");
  await show("visible");
  assert.equal(marks(), 3);
  await wait(1_000);
  assert.equal(app.findAll(".kit-warn-text").length, 0);
  assert.equal(marks(), 1);
  assert.doesNotMatch(app.text(), /over its limit|log is full/);
  assert.match(app.text(), /Connecting…/);

  newest().send("machine", healthyMachine);
  await flushPromises();
  assert.equal(marks(), 1);
  assert.doesNotMatch(app.text(), /Connecting…/);
});
