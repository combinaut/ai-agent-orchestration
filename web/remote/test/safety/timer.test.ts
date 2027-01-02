import { useSafety } from "#app/safety/useSafety.ts";
import { Session } from "#app/session/Session.ts";
import { fakeWaits } from "#test/waits.ts";
import assert from "node:assert/strict";
import { test, vi } from "vitest";
import { effectScope } from "vue";

test("no timer of Safety runs after its scope has ended", () => {
  fakeWaits();
  const session = new Session({ clear() {}, forget() {} });
  session.isConfirmed.value = true;
  const scope = effectScope();
  scope.run(() => useSafety(session));
  session.isAway.value = true;
  session.isConfirmed.value = false;
  session.isAway.value = false;
  assert.equal(vi.getTimerCount(), 1);

  scope.stop();
  assert.equal(vi.getTimerCount(), 0);
});
