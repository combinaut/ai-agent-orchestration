import {
  machineProblem,
  machineSummary,
  moreHasProblem,
  safetyProblem,
  safetySummary,
} from "#app/more/words.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import { json, signedIn } from "#test/fakeMac.ts";
import { FakeStream } from "#test/fakeStream.ts";
import { claudeUsage, empty as emptyMachine, full as fullMachine } from "#test/machine/sample.ts";
import { openApp } from "#test/openApp.ts";
import { full as fullSafety, fullLog, unreadableLog } from "#test/safety/sample.ts";
import { enableAutoUnmount, flushPromises } from "@vue/test-utils";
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
  assert.equal(safetyProblem({ kind: "Loading" }), false);
  assert.equal(safetyProblem({ kind: "Loaded", data: fullSafety }), false);
  assert.equal(safetyProblem({ kind: "Failed" }), true);
  assert.equal(safetyProblem({ kind: "Loaded", data: fullLog }), true);
  assert.equal(safetyProblem({ kind: "Loaded", data: unreadableLog }), true);
});

test("summaries reflect live problems, failures, and normal states", () => {
  const unavailable: MachineSnapshot = {
    ...emptyMachine,
    status: { kind: "Unavailable", data: { since_utc: 10 } },
  };

  assert.equal(machineSummary(healthyMachine, false), "AI usage, Mac health, watchers");
  assert.equal(machineSummary(fullMachine, false), "Needs attention");
  assert.equal(machineSummary(fullMachine, true), "AI usage, Mac health, watchers");
  assert.equal(machineSummary(unavailable, false), "Machine data unavailable");
  assert.equal(
    safetySummary({ kind: "Loaded", data: fullSafety }),
    "Devices, session, activity log",
  );
  assert.equal(safetySummary({ kind: "Loaded", data: fullLog }), "Needs attention");
  assert.equal(safetySummary({ kind: "Failed" }), "Safety data unavailable");
  assert.equal(moreHasProblem(healthyMachine, false, { kind: "Loading" }), false);
  assert.equal(moreHasProblem(healthyMachine, false, { kind: "Failed" }), true);
});

test("narrow shows four tabs with More navigating to Machine, Safety and back", async () => {
  history.replaceState(null, "", "/");
  const { app, newest } = await openApp(
    { "/api/session": [signedIn()], "/api/safety": [json(fullSafety)] },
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

  await click(app.findAll(".kit-row button")[0]);
  assert.equal(location.pathname, "/machine");
  assert.equal(app.findAll("nav button")[3]?.attributes("aria-current"), "page");

  await click(app.find("button.k-navbar-back-link"));
  await click(app.findAll(".kit-row button")[1]);
  assert.equal(location.pathname, "/safety");
  assert.equal(app.find("button.k-navbar-back-link").exists(), true);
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
  assert.equal(hasMark(), false);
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

  await click(app.find("button.k-navbar-back-link"));
  await click(app.findAll(".kit-row button")[1]);
  assert.equal(hasMark(), false);
});
