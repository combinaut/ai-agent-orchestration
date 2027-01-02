import { clean, refusal, MIB, problem } from "#app/chat/upload.ts";
import assert from "node:assert/strict";
import { test } from "vitest";

test("a basename keeps a valid suffix within 128 UTF-8 bytes", () => {
  assert.equal(clean("\u0000/a\\b\u0085\u2028\u202e\u2067"), "ab");
  assert.equal(clean("🍎".repeat(40) + ".DOCX"), "🍎".repeat(30) + ".DOCX");
  assert.equal(clean("a".repeat(128) + ".?!"), "a".repeat(128));
});
const check = (size: number, others: number[] = [], name = "a") =>
  refusal(
    { size, name },
    others.map((bytes) => ({ size: bytes })),
  );
test("four slots, 512 MiB each, one GiB total", () => {
  const big = 512 * MIB;

  assert.match(check(1, [], " ") ?? "", /name/);
  assert.match(check(0) ?? "", /empty/);
  assert.equal(check(big), undefined);
  assert.match(check(big * 2) ?? "", /512/);
  assert.equal(check(big, [big]), undefined);
  assert.match(check(1, [big, big]) ?? "", /1 GiB/);
  assert.match(check(1, [1, 1, 1, 1]) ?? "", /4 files/);
});
test.each([
  [0, "Connection"],
  [401, "Sign in"],
  [408, "timed out"],
  [413, "too large"],
  [429, "Too many"],
  [503, "busy"],
  [507, "space"],
] as const)("explains %s", (status, word) => {
  assert.ok(problem(status).includes(word));
});
