import { type Pause, UNREADABLE } from "#app/live/pause.ts";
import LiveState from "#app/live/LiveState.vue";
import { enableAutoUnmount, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

const PAUSE: Pause = { text: "Live updates paused.", reload: false };
const CONNECTING: Pause = { text: "Connecting…", reload: false, connecting: true };
const open = (pause?: Pause, dataFrom?: number) => mount(LiveState, { props: { pause, dataFrom } });

test("the bar says how old the rows are, then that they are live again", async () => {
  const bar = open(undefined, 1_800_000_000);
  assert.equal(bar.text(), "");

  await bar.setProps({ pause: PAUSE });
  assert.match(bar.text(), /Live updates paused\..*Offline, as of/s);

  vi.advanceTimersByTime(1_000);
  await bar.setProps({ pause: undefined });
  assert.equal(bar.text(), "Back online");

  await vi.advanceTimersByTimeAsync(1_800);
  assert.equal(bar.text(), "");
});

test.each([undefined, 1_800_000_000])(
  "a new connection is one word, then nothing",
  async (from) => {
    const bar = open(CONNECTING, from);
    assert.equal(bar.text(), "Connecting…");
    await bar.setProps({ pause: undefined });
    assert.equal(bar.text(), "");
  },
);

test("without rows a lost connection reads as connecting, until the page stops trying", async () => {
  const bar = open(PAUSE);
  assert.equal(bar.find("[aria-hidden]").text(), "Connecting…");
  assert.equal(bar.find(".sr-only").text(), "Live updates paused.");
  await bar.setProps({ pause: { ...PAUSE, reload: true } });
  assert.equal(bar.text(), "");
});

test("the bar stays empty beside data that cannot be read", () => {
  assert.equal(open({ text: UNREADABLE, reload: false }, 1_800_000_000).text(), "");
});
