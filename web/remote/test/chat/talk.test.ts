import { LIMITS, withEarlier, withLatest } from "#app/chat/talk.ts";
import { item, pageOf } from "#test/chat/sample.ts";
import assert from "node:assert/strict";
import { test } from "vitest";

const ids = (talk: { items: { id: string }[] }) => talk.items.map(({ id }) => id).join(" ");
const items = (...names: string[]) => names.map((name) => item(name));
const many = (from: number, count: number) =>
  Array.from({ length: count }, (_, at) => item(`n${from + at}`));

test("the latest window replaces known items and goes on behind them", () => {
  const first = withLatest(undefined, pageOf(items("a", "b"), { before: "p0" }), false);
  const next = withLatest(
    first,
    pageOf([item("b", "Agent", "more"), item("c")], { before: "p1" }),
    false,
  );

  assert.equal(ids(next), "a b c");
  assert.equal(next.items[1]?.text, "more");
  assert.equal(next.before, "p0");
});

test("earlier items come first, once, with the next cursor", () => {
  const talk = withLatest(undefined, pageOf(items("c", "d"), { before: "p1" }), false);
  const next = withEarlier(talk, pageOf(items("a", "b", "c"), { before: null }));

  assert.equal(ids(next), "a b c d");
  assert.equal(next.before, null);
});

test("a window without a common item starts anew, and waits for a reader", () => {
  const talk = withLatest(undefined, pageOf(items("a", "b"), { before: "p0" }), false);
  const far = pageOf(items("x", "y"), { before: "p9" });

  assert.equal(ids(withLatest(talk, far, false)), "x y");
  assert.equal(withLatest(talk, far, false).before, "p9");
  const held = withLatest(talk, far, true);
  assert.equal(ids(held), "a b");
  assert.equal(held.behind, "steps");
  assert.equal(ids(withLatest(held, far, false)), "x y");
});

test("a new session replaces the conversation, and waits for a reader", () => {
  const talk = withLatest(undefined, pageOf(items("a", "b"), { before: "p0" }), false);
  const other = pageOf(items("a"), { generation: "g2" });

  assert.equal(ids(withLatest(talk, other, false)), "a");
  const held = withLatest(talk, other, true);
  assert.equal(ids(held), "a b");
  assert.equal(held.behind, "session");
  assert.equal(held.before, null);
});

test("the memory stays bounded at both ends", () => {
  let talk = withLatest(undefined, pageOf(many(1_000, 200), { before: "p0" }), false);
  const next = pageOf(many(1_150, 200), { before: "p1" });
  const trimmed = withLatest(talk, next, false);
  assert.equal(trimmed.items.length, 200);
  assert.equal(trimmed.before, "p1");
  assert.equal(withLatest(talk, next, true).behind, "steps");

  talk = withEarlier(talk, pageOf(many(800, 200), { before: "p2" }));
  assert.equal(talk.items.length, LIMITS.items);
  assert.equal(talk.items[0]?.id, "n800");
  assert.equal(talk.behind, "steps");
});
