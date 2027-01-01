import { lookOf } from "#app/platform.ts";
import assert from "node:assert/strict";
import { test } from "vitest";

test.each([
  ["Mozilla/5.0 (Linux; Android 16; Pixel 10) Chrome/143", "material"],
  ["Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X) Safari", "ios"],
  ["Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari", "ios"],
])("%s", (agent, look) => {
  assert.equal(lookOf(agent), look);
});
