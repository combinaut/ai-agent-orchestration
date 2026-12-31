import { type Pause, UNREADABLE } from "#app/live/Live.ts";
import LiveState from "#app/live/LiveState.vue";
import { enableAutoUnmount, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

enableAutoUnmount(afterEach);
beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

const PAUSE: Pause = { text: "Live updates paused.", reload: false };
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

test("a short renewal of the stream ends without a word", async () => {
  const bar = open(PAUSE, 1_800_000_000);
  vi.advanceTimersByTime(300);
  await bar.setProps({ pause: undefined });
  assert.equal(bar.text(), "");
});

test("the bar stays empty without rows and beside data that cannot be read", () => {
  assert.equal(open(PAUSE).text(), "");
  assert.equal(open({ text: UNREADABLE, reload: false }, 1_800_000_000).text(), "");
});
