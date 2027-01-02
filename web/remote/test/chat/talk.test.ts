import { hasRoom, LIMITS, withEarlier, withLatest } from "#app/chat/talk.ts";
import { item, pageOf } from "#test/chat/sample.ts";
import assert from "node:assert/strict";
import { test } from "vitest";

const ids = (talk: { items: { id: string }[] }) => talk.items.map(({ id }) => id).join(" ");
const items = (...names: string[]) => names.map((name) => item(name));
const big = (id: string) => item(id, "Agent", "x".repeat(300 * 1_024));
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

test.for(["g1", "g2"])("the first words after an empty page are fresh, from %s", (generation) => {
  const empty = withLatest(undefined, pageOf([]), false);
  const first = pageOf(items("a", "b"), { generation, before: "p0" });

  assert.deepEqual(withLatest(empty, first, true), withLatest(undefined, first, false));
});

test("at the end the oldest items leave, up to where a page began", () => {
  let talk = withLatest(undefined, pageOf(many(2_000, 20), { before: "p2000" }), false);

  for (let from = 1_800; from >= 1_200; from -= 200) {
    talk = withEarlier(talk, pageOf(many(from, 200), { before: `p${from}` }));
  }

  const near = withLatest(talk, pageOf(many(2_010, 200), { before: "p2010" }), false);
  assert.equal(near.items.length, 1_010);
  const next = withLatest(near, pageOf(many(2_200, 20), { before: "p2200" }), false);
  assert.equal(next.items.length, 1_020);
  const cut = withLatest(next, pageOf(many(2_210, 20), { before: "p2210" }), false);
  assert.equal(cut.items[0]?.id, "n1400");
  assert.equal(cut.before, "p1400");
  assert.equal(cut.items.at(-1)?.id, "n2229");
  assert.equal(cut.behind, undefined);
});

test("a reader of a full memory keeps every item", () => {
  const talk = withLatest(undefined, pageOf(many(1_000, 1_000), { before: "p0" }), false);
  const held = withLatest(talk, pageOf(many(1_990, 100), { before: "p1" }), true);
  assert.equal(ids(held), ids(talk));
  assert.equal(held.behind, "steps");
});

test("earlier items push out the newest, but none that the reader is near", () => {
  const talk = withLatest(undefined, pageOf(many(1_000, 1_000), { before: "p0" }), false);
  const older = pageOf(many(800, 200), { before: "p1" });
  const next = withEarlier(talk, older, "n1100");
  assert.equal(next.items.length, LIMITS.items);
  assert.equal(next.items[0]?.id, "n800");
  assert.equal(next.behind, "steps");

  assert.equal(withEarlier(talk, older, "n1950").items.at(-1)?.id, "n1950");
  assert.equal(withEarlier(talk, older).items.length, 1_200);
});

test("letters count as well as items", () => {
  const talk = withLatest(
    undefined,
    pageOf([big("a"), big("b"), big("c")], { before: "p" }),
    false,
  );

  assert.equal(hasRoom(talk, "b"), true);
  assert.equal(hasRoom(talk), false);
  assert.equal(ids(withEarlier(talk, pageOf([big("z")], { before: "o" }), "a")), "z a b");
});

/** The newest 100 items with three pages of 400 before them, read one by one. */
const stitched = () => {
  let talk = withLatest(undefined, pageOf(many(1_299, 100), { before: "p1299" }), false);

  for (const from of [899, 499, 99]) {
    talk = withEarlier(talk, pageOf(many(from, 400), { before: `p${from}` }));
  }

  return talk;
};

test.for([
  ["that overlaps", 0, 100],
  ["without a common item", 0, 99],
] as const)("a long stitched window %s keeps a true cursor and the cap", ([, from, count]) => {
  const kept = withLatest(undefined, pageOf(many(from, count)), false);
  const next = withLatest(kept, stitched(), false);

  assert.equal(next.items[0]?.id, "n499");
  assert.equal(next.items.length, 900);
  assert.equal(next.before, "p499");
  assert.equal(next.behind, undefined);
});

test("a page that is larger than the cap stays whole with its cursor", () => {
  const first = withLatest(undefined, pageOf(many(0, 10)), false);
  const next = withLatest(first, pageOf(many(5, 1_100), { before: "p5" }), false);

  assert.equal(next.items.length, 1_100);
  assert.equal(next.before, "p5");
});
