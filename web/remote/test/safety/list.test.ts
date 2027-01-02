import SafetyDetail from "#app/safety/SafetyDetail.vue";
import SafetyList from "#app/safety/SafetyList.vue";
import { capitalize } from "#app/kit/text.ts";
import { detailTitle, itemsOf, type SafetyLoad } from "#app/safety/words.ts";
import { Session } from "#app/session/Session.ts";
import type { Safety } from "#app/types/Safety.ts";
import { mountInApp } from "#test/inApp.ts";
import { empty, full, fullLog, phone, tablet, unreadableLog } from "#test/safety/sample.ts";
import assert from "node:assert/strict";
import { test } from "vitest";
import { h } from "vue";

const HOSTILE = "<img src=x onerror=alert(1)>";
const session = new Session({ clear() {}, forget() {} });
const listOf = (state: SafetyLoad) =>
  mountInApp(() => h(SafetyList, { state, session, paused: false }));
const detailOf = (state: SafetyLoad, index?: number) => {
  const item = index === undefined ? undefined : itemsOf(state)[index];

  return mountInApp(() => h(SafetyDetail, { state, item }));
};

test("loading, failed, empty and full are four distinct pictures", () => {
  const loading = listOf({ kind: "Loading" }).text();
  assert.match(loading, /Loading safety status….*Sign out/s);
  assert.doesNotMatch(
    loading,
    /No events recorded|No paired devices|Remote app is on|Could not load/,
  );

  const failed = listOf({ kind: "Failed" }).text();
  assert.match(failed, /Could not load safety data.*Try again.*Safety data unavailable.*Sign out/s);
  assert.doesNotMatch(failed, /No events recorded|No paired devices|Remote app is on|0 paired/);

  const emptyText = listOf({ kind: "Loaded", data: empty }).text();
  assert.match(emptyText, /No paired devices\..*The log is 0% full\..*No events recorded\./s);
  assert.doesNotMatch(emptyText, /paused/);

  const fullText = listOf({ kind: "Loaded", data: full }).text();
  assert.match(fullText, /Work iPhone.*This device.*Studio iPad.*Paired/s);
  assert.match(fullText, /Remote app is on.*Running.*Stays signed in for 12 hours without use/s);
  assert.match(fullText, /Signed in.*Locked out.*A removed device.*Started/s);
  assert.match(fullText, /orch remote lock-out NAME.*orch remote off/s);
});

test("full log and unreadable log show distinct alerts and never claim no events when unreadable", () => {
  const fullState: SafetyLoad = { kind: "Loaded", data: fullLog };
  assert.match(
    listOf(fullState).text(),
    /Sign-in and pairing are paused, because the log has no room\./,
  );
  assert.match(detailOf(fullState).text(), /100% of 32 MiB used/);

  const unreadableState: SafetyLoad = { kind: "Loaded", data: unreadableLog };
  const unreadableText = listOf(unreadableState).text();
  assert.match(unreadableText, /The log cannot be read, so nobody can sign in\./);
  assert.doesNotMatch(unreadableText, /No events recorded/);
  assert.match(detailOf(unreadableState).text(), /Log space\s*Unavailable/);
});

test("device cap reached shows the cap notice in list and overview", () => {
  const devices = Array.from({ length: 8 }, (_, index) => ({
    ...tablet,
    name: `Device ${index + 1}`,
    current: index === 0,
  }));
  const state: SafetyLoad = { kind: "Loaded", data: { ...full, devices } };

  assert.match(listOf(state).text(), /Device limit reached \(8 of 8 paired\)\./);
  assert.match(detailOf(state).text(), /8 paired \(cap: 8\)/);
});

test("detail shows device, activity entry, overview, loading and failed states", () => {
  const loaded: SafetyLoad = { kind: "Loaded", data: full };

  assert.equal(detailTitle({ kind: "Loading" }), "Safety");
  assert.equal(detailTitle({ kind: "Failed" }), "Safety data unavailable");
  assert.equal(detailTitle(loaded), "Safety overview");
  assert.match(detailOf({ kind: "Loading" }).text(), /Loading safety status…/);
  assert.match(detailOf({ kind: "Failed" }).text(), /Could not load safety data\./);
  assert.match(
    detailOf(loaded).text(),
    /Stays signed in for 12 hours without use.*2 paired \(cap: 8\).*14% of 32 MiB/s,
  );
  assert.match(detailOf(loaded, 0).text(), /Work iPhone.*2026-12-01.*This device/s);
  assert.match(detailOf(loaded, 2).text(), /Signed in.*Work iPhone/s);
});

test("hostile text in devices and log entries stays text", () => {
  const bad: Safety = {
    captured_utc: 1_767_180_000,
    stay: "30 days",
    devices: [{ ...phone, name: HOSTILE, paired: HOSTILE }],
    log: {
      percent: 5,
      full: false,
      entries: [{ event: HOSTILE, device: HOSTILE, time_utc: 1_767_179_000 }],
    },
  };
  const state: SafetyLoad = { kind: "Loaded", data: bad };

  for (const view of [listOf(state), detailOf(state, 0), detailOf(state, 1)]) {
    assert.equal(view.find("img").exists(), false);
    assert.ok(view.text().includes(HOSTILE));
  }
});

test("capitalize handles empty and non-empty strings", () => {
  assert.equal(capitalize(""), "");
  assert.equal(capitalize("signed in"), "Signed in");
});
