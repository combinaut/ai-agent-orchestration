import { usePageVisits } from "#app/session/usePageVisits.ts";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";
import { effectScope } from "vue";

afterEach(() => vi.restoreAllMocks());

test("each return to the page counts once, hiding and leaving end it", () => {
  const seen: string[] = [];
  const state = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  const scope = effectScope();
  scope.run(() =>
    usePageVisits({ come: () => seen.push("come"), leave: () => seen.push("leave") }),
  );
  dispatchEvent(new Event("pageshow"));
  assert.deepEqual(seen, ["come"]);

  state.mockReturnValue("hidden");
  document.dispatchEvent(new Event("visibilitychange"));
  dispatchEvent(new Event("pagehide"));
  assert.deepEqual(seen, ["come", "leave"]);

  state.mockReturnValue("visible");
  dispatchEvent(new Event("pageshow"));
  document.dispatchEvent(new Event("visibilitychange"));
  assert.deepEqual(seen, ["come", "leave", "come"]);

  scope.stop();
  assert.deepEqual(seen, ["come", "leave", "come", "leave"]);
});
