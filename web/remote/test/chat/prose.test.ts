import { inlineOf, proseOf } from "#app/chat/prose.ts";
import assert from "node:assert/strict";
import { test } from "vitest";

const linksIn = (text: string) => inlineOf(text).filter(({ kind }) => kind === "link");

test("headings, lists, code and paragraphs become typed parts", () => {
  const text = "# Title\nOne\ntwo\n\n- a\n- b\n\n3. c\n4. d\n\n```ts\nlet  x\n\n- y\n```\nEnd";

  assert.deepEqual(proseOf(text), [
    { kind: "heading", text: "Title" },
    { kind: "text", text: "One\ntwo" },
    { kind: "bullets", lines: ["a", "b"] },
    { kind: "numbers", lines: ["c", "d"], start: 3 },
    { kind: "code", text: "let  x\n\n- y" },
    { kind: "text", text: "End" },
  ]);
});

test("code without an end keeps every line", () => {
  assert.deepEqual(proseOf("```\none\n# two"), [{ kind: "code", text: "one\n# two" }]);
});

test("bold, code and links are parts of a line and markup stays text", () => {
  assert.deepEqual(inlineOf("**Done** in `a <b>` <img src=x>"), [
    { kind: "bold", text: "Done" },
    { kind: "text", text: " in " },
    { kind: "code", text: "a <b>" },
    { kind: "text", text: " <img src=x>" },
  ]);
});

test("a link shows its whole address and leaves the full stop outside", () => {
  assert.deepEqual(inlineOf("See [here](https://example.org/a?b=1)."), [
    { kind: "text", text: "See [here](" },
    { kind: "link", text: "https://example.org/a?b=1" },
    { kind: "text", text: ")." },
  ]);
});

const JAVA = "https://en.wikipedia.org/wiki/Java_(programming_language)";

test.for([
  ["bare", "", ""],
  ["in Markdown", "[Java](", ")."],
  ["in parentheses", "(see ", ")."],
  ["before a full stop", "See ", "."],
] as const)("a link %s keeps its own parentheses", ([, before, after]) => {
  assert.deepEqual(
    inlineOf(before + JAVA + after).filter(({ text }) => text !== ""),
    [
      { kind: "text", text: before } as const,
      { kind: "link", text: JAVA } as const,
      { kind: "text", text: after } as const,
    ].filter(({ text }) => text !== ""),
  );
});

test.for([
  "http://example.org",
  "javascript:alert(1)",
  "HTTPS:evil",
  "https://github.com@evil.example/x",
  "https://exämple.org/a",
  "https://example.org/ä",
  "https://example.org/\u202Egpj",
  "https://",
  "xhttps://example.org",
])("%s is no link", (text) => {
  assert.deepEqual(linksIn(text), []);
});

test("characters that turn or hide text are shown as a mark", () => {
  assert.deepEqual(inlineOf("a\u202Eb\u0007c\td"), [{ kind: "text", text: "a\uFFFDb\uFFFDc\td" }]);
});

test("a long hostile line is read in one pass", () => {
  for (const part of ["**", "`", "https://", "[", "https://a."]) {
    const text = part.repeat(16_000);
    const from = performance.now();
    assert.equal(
      inlineOf(text)
        .map((one) => one.text)
        .join("").length > 0,
      true,
    );
    assert.ok(performance.now() - from < 1_000, part);
  }
});

test("a number that does not go on after a blank line starts a new list", () => {
  assert.deepEqual(proseOf("1. a\n\n2. b\n\n1. c"), [
    { kind: "numbers", lines: ["a", "b"], start: 1 },
    { kind: "numbers", lines: ["c"], start: 1 },
  ]);
});
