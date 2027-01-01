import {
  blocksOf,
  diffLines,
  eventsText,
  linesOf,
  messageOf,
  stepsText,
} from "#app/chat/blocks.ts";
import { item } from "#test/chat/sample.ts";
import assert from "node:assert/strict";
import { test } from "vitest";

test("consecutive steps share one block and other items stand alone", () => {
  const blocks = blocksOf([
    item("a", "Owner"),
    item("b", "Command"),
    item("c", "Output"),
    item("d", "Gap"),
    item("e", "Diff"),
    item("f"),
  ]);

  assert.deepEqual(
    blocks.map(({ id, steps }) => [id, steps?.map((step) => step.id)]),
    [
      ["a", undefined],
      ["b", ["b", "c"]],
      ["d", undefined],
      ["e", ["e"]],
      ["f", undefined],
    ],
  );
});

test("events fold together and never with commands", () => {
  const blocks = blocksOf([
    item("a", "Command"),
    item("b", "Event"),
    item("c", "Event"),
    item("d", "Command"),
    item("e", "Event"),
  ]);

  assert.deepEqual(
    blocks.map(({ run, steps }) => [run, steps?.map((step) => step.id)]),
    [
      ["work", ["a"]],
      ["events", ["b", "c"]],
      ["work", ["d"]],
      ["events", ["e"]],
    ],
  );
});

test.for([
  ["Title\n\nOne\n  two", { title: "Title", body: "One\n  two" }],
  ["Title", { title: "Title", body: "" }],
  ["\nOnly a body", { title: "Message", body: "Only a body" }],
] as const)("the first line of an event is its title: %#", ([text, event]) => {
  assert.deepEqual(messageOf(item("a", "Event", text)), event);
});

test("one closed event shows its title, an open or longer run its number", () => {
  const one = [item("a", "Event", "Monitor event\nbody")];
  const two = [...one, item("b", "Event", "Other")];

  assert.equal(eventsText(one, false), "Monitor event");
  assert.equal(eventsText(one, true), "1 message");
  assert.equal(eventsText(two, false), "2 messages");
  assert.equal(eventsText(two, true), "2 messages");
});

test("each output follows the command of its call", () => {
  const [block] = blocksOf([
    item("c1", "Command", "one", "1"),
    item("c2", "Command", "two", "2"),
    item("o1", "Output", "", "1"),
    item("o2", "Output", "", "2"),
    item("o3", "Output", "", "elsewhere"),
    item("o4", "Output"),
  ]);

  assert.deepEqual(
    block?.steps?.map((step) => step.id),
    ["c1", "o1", "c2", "o2", "o3", "o4"],
  );
});

test.for([
  [[item("a", "Command")], "Ran 1 command"],
  [[item("a", "Command"), item("b", "Output"), item("c", "Command")], "Ran 2 commands"],
  [[item("a", "Diff")], "1 change"],
  [[item("a", "Command"), item("b", "Diff"), item("c", "Diff")], "Ran 1 command, 2 changes"],
  [[item("a", "Output")], "1 output"],
] as const)("the quiet line counts the steps: %#", ([steps, text]) => {
  assert.equal(stepsText([...steps]), text);
});

test("a diff names added and removed lines and keeps every sign", () => {
  assert.deepEqual(diffLines("--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n same"), [
    { text: "--- a/x", tone: "head" },
    { text: "+++ b/x", tone: "head" },
    { text: "@@ -1 +1 @@", tone: "head" },
    { text: "-old", tone: "cut" },
    { text: "+new", tone: "add" },
    { text: " same", tone: "same" },
  ]);
  assert.equal(diffLines("@@ -1 +1 @@\n--- old list\n+++ new list")[1]?.tone, "cut");
});

test("the file names of each file in a diff are heads", () => {
  const file = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new";
  const tones = ["same", "head", "head", "head", "cut", "add"];
  assert.deepEqual(
    diffLines(`${file}\n${file}`).map(({ tone }) => tone),
    [...tones, ...tones],
  );
});

const image = (id: string, call: string) => ({
  ...item(id, "Output", "", call),
  attachment: "Picture" as const,
});

test("a picture run ends at words, a new record or another tool call", () => {
  const lines = linesOf([
    image("3-0", "a"),
    image("3-1", "a"),
    item("3-2", "Output", "Picture", "a"),
    image("3-3", "a"),
    image("3-4", "b"),
    image("4-0", "b"),
  ]);
  assert.deepEqual(
    lines.map(({ item: part, count }) => [part.id, count]),
    [
      ["3-0", 2],
      ["3-2", 1],
      ["3-3", 1],
      ["3-4", 1],
      ["4-0", 1],
    ],
  );
});

test("pictures in adjacent owner messages stay in separate bubbles", () => {
  const photo = { ...item("1-1", "Owner", "Picture"), attachment: "Picture" as const };
  const blocks = blocksOf([item("1-0", "Owner"), photo, { ...photo, id: "2-0" }]);
  assert.deepEqual(
    blocks.map((block) => block.id),
    ["1-0", "2-0"],
  );
  assert.deepEqual(blocks[0]?.parts?.[1], photo);
});
