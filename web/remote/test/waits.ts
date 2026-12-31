import { onTestFinished, vi } from "vitest";

/** Lets a test decide when the timers of the page end. */
export function fakeWaits() {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  onTestFinished(() => void vi.useRealTimers());

  return (ms: number) => vi.advanceTimersByTimeAsync(ms);
}
