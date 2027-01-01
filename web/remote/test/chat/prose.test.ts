import { inlineOf } from "#app/chat/inline.ts";
import { proseOf } from "#app/chat/prose.ts";
import assert from "node:assert/strict";
import { test } from "vitest";

const linksIn = (text: string) => inlineOf(text).filter(({ kind }) => kind === "link");
const addressesIn = (text: string) => linksIn(text).map((link) => link.text);
const wordsOf = (text: string) =>
  inlineOf(text)
    .map((part) => part.text)
    .join("");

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

test("bold and code are parts of a line and markup stays text", () => {
  assert.deepEqual(inlineOf("**Done** in `a <b>` <img src=x>"), [
    { kind: "bold", text: "Done" },
    { kind: "text", text: " in " },
    { kind: "code", text: "a <b>" },
    { kind: "text", text: " <img src=x>" },
  ]);
});

test.for([
  ["See [here](https://example.org/a?b=1).", "See here (", "https://example.org/a?b=1", ")."],
  ["[Yahoo!](https://a.example/Yahoo!).", "Yahoo! (", "https://a.example/Yahoo!", ")."],
  ["![a photo](https://a.example/p.png)", "a photo (", "https://a.example/p.png", ")"],
  ['[a](https://a.example/b "Title")', "a (", "https://a.example/b", ' "Title")'],
  ["URL=https://a.example/b.", "URL=", "https://a.example/b", "."],
  ["*https://a.example/b*", "*", "https://a.example/b", "*"],
  ["(see https://a.example/b)", "(see ", "https://a.example/b", ")"],
] as const)("%s shows its words and its whole address", ([text, before, address, after]) => {
  assert.deepEqual(inlineOf(text), [
    { kind: "text", text: before },
    { kind: "link", text: address },
    { kind: "text", text: after },
  ]);
});

test.for(["[https://a.example/b](https://a.example/b)", "**https://a.example/b**"])(
  "%s shows its address once",
  (text) => {
    assert.deepEqual(inlineOf(text), [{ kind: "link", text: "https://a.example/b" }]);
  },
);

const ONE = "https://first.example/a";
const TWO = "https://second.example/b";

test.for([
  ["side by side", `[one](${ONE})[two](${TWO})`],
  ["with a word between", `[one](${ONE}) and [two](${TWO})`],
  ["in the text of a link", `[${ONE}](${TWO})`],
  ["as a picture in a link", `[![one](${ONE})](${TWO})`],
  ["in parentheses", `(${ONE})(${TWO})`],
  ["in brackets", `[${ONE}][${TWO}]`],
  ["in angle brackets", `<${ONE}><${TWO}>`],
  ["in angle brackets in Markdown", `[one](<${ONE}>)[two](<${TWO}>)`],
  ["bare before Markdown", `${ONE}[two](${TWO})`],
  ["bare before a picture", `${ONE}![two](${TWO})`],
  ["with a bar", `|${ONE}|${TWO}|`],
  ["with a title", `[one](${ONE} "One")[two](${TWO} "Two")`],
  ["bare before a text of two words", `${ONE}[second site](${TWO})`],
  ["bare before a picture of two words", `${ONE}![a photo](${TWO})`],
  ["with a dash", `${ONE}—${TWO}`],
] as const)("two links %s go to their own hosts", ([, text]) => {
  assert.deepEqual(addressesIn(text), [ONE, TWO]);
});

test.for([
  ONE + TWO,
  `${ONE},${TWO}`,
  `${ONE}(${TWO})`,
  `${ONE},${TWO.toUpperCase()}`,
  `${ONE},http://second.example/b`,
])("bare addresses without a space or bar between them are one link: %s", (text) => {
  assert.deepEqual(inlineOf(text), [{ kind: "link", text }]);
});

test.for([
  "https://first.example/a(b)",
  "https://en.wikipedia.org/wiki/Java_(programming_language)",
  "https://first.example/a?list[]=1&list[]=2",
  "https://first.example/a[0]",
  "https://first.example/_a_/__init__.py",
  "https://first.example/go?to=https://second.example/b",
  "https://first.example/web/2020/https://second.example/b",
  "https://[2001:db8::1]/a",
])("%s is one link, alone, in a sentence and in Markdown", (address) => {
  for (const text of [address, `See ${address}.`, `(${address})`, `[one](${address}).`]) {
    assert.deepEqual(addressesIn(text), [address], text);
  }

  assert.deepEqual(addressesIn(`[one](${address})[two](${address})`), [address, address]);
});

test.for([
  "http://example.org",
  "javascript:alert(1)",
  "HTTPS:evil",
  "https://github.com@evil.example/x",
  "https://github.com:443@evil.example/x",
  "[GitHub](https://github.com@evil.example/x)",
  "[here](http://example.org)",
  "[here](javascript:alert(1))",
  "[here](https://exämple.org/a)",
  "[here](https://example.org/&#x202E;gpj)",
  "https://exämple.org/a",
  "https://example.org/ä",
  "https://example.org/\u202Egpj",
  "https://",
  "xhttps://example.org",
])("%s is no link", (text) => {
  assert.deepEqual(linksIn(text), []);
});

test.for([
  ["an address that is no link", "[here](http://example.org/a)", "here (http://example.org/a)"],
  ["a file", "[src/a.rs](src/a.rs)", "src/a.rs"],
  ["a hidden character in an address", "[a](b&#x202E;c)", "a (b\uFFFDc)"],
] as const)("%s is readable text", ([, text, words]) => {
  assert.deepEqual(inlineOf(text), [{ kind: "text", text: words }]);
});

test.for(["_a_ __b__ c_d", "~~a~~", "\\*a &lt; <b>", "  a  \n   b\\\nc", "[1]: b", "*a*"])(
  "%j stays as it is written",
  (text) => {
    assert.equal(wordsOf(text), text);
  },
);

test("characters that turn or hide text are shown as a mark", () => {
  assert.deepEqual(inlineOf("a\u202Eb\u0007c\td"), [{ kind: "text", text: "a\uFFFDb\uFFFDc\td" }]);
});

const HOSTILE = [
  "**",
  "`",
  "https://",
  "[",
  "https://a.",
  "https://a[",
  "https://a(",
  "https://a)",
  "/https://a[",
  "https://a](",
  "![",
  "[a](",
  "|",
  "- ",
  "> ",
  "- a\n",
  "1. a\n\n",
  "```\n",
];

test.for(HOSTILE)("%j over and over is read in one pass", (part) => {
  const text = part.repeat(16_000);
  const from = performance.now();
  assert.ok(proseOf(text).length > 0);
  assert.ok(inlineOf(text).length > 0);
  assert.ok(performance.now() - from < 1_000);
});

test("a number that does not go on after a blank line starts a new list", () => {
  assert.deepEqual(proseOf("1. a\n\n2. b\n\n1. c"), [
    { kind: "numbers", lines: ["a", "b"], start: 1 },
    { kind: "numbers", lines: ["c"], start: 1 },
  ]);
});

test("a list in a list keeps the numbers of both", () => {
  assert.deepEqual(proseOf("1. a\n    1. b\n    2. c\n2. d\n   - e\n3. f"), [
    { kind: "numbers", lines: ["a"], start: 1 },
    { kind: "numbers", lines: ["b", "c"], start: 1 },
    { kind: "numbers", lines: ["d"], start: 2 },
    { kind: "bullets", lines: ["e"] },
    { kind: "numbers", lines: ["f"], start: 3 },
  ]);
});

test.for(["| a | b |\n|---|---|\n| 1 | 2 | 3 |", "> a\n> b", "[1]: https://a.example", "---"])(
  "%j stays text",
  (text) => {
    assert.deepEqual(proseOf(text), [{ kind: "text", text }]);
  },
);

test("a list that is too deep for the parser stays text", () => {
  const text = `${"- ".repeat(60)}end`;
  assert.deepEqual(proseOf(text), [{ kind: "text", text }]);
});
