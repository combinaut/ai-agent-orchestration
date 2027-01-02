import { inlineOf } from "#app/chat/inline.ts";
import { type Prose, proseOf } from "#app/chat/prose.ts";
import { LINKS, WHOLE } from "#test/chat/links.ts";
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

test("a nested list keeps its depth", () => {
  assert.deepEqual(proseOf("- Mac\n  - Restart\n- Phone\n  1. Reconnect\n     - Wait"), [
    { kind: "bullets", lines: ["Mac"] },
    { kind: "bullets", lines: ["Restart"], depth: 1 },
    { kind: "bullets", lines: ["Phone"] },
    { kind: "numbers", lines: ["Reconnect"], start: 1, depth: 1 },
    { kind: "bullets", lines: ["Wait"], depth: 2 },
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

test.for(LINKS)("%j shows %j", ([text, words, addresses]) => {
  assert.equal(wordsOf(text), words);
  assert.deepEqual(addressesIn(text), addresses);
});

test.for(WHOLE)("%s is one link, alone, in a sentence and in Markdown", (address) => {
  for (const text of [address, `See ${address}.`, `(${address})`, `[one](${address}).`]) {
    assert.deepEqual(addressesIn(text), [address], text);
  }

  assert.deepEqual(addressesIn(`[one](${address})[two](${address})`), [address, address]);
});

const PIECES = [
  ..."[]()!`|*<>,:.@ \n",
  "](",
  "![",
  "**",
  " ",
  "https:",
  "https://",
  "https://one.example",
  "https://two.example/b",
  "https://three.example/c(d)",
  "http://four.example/e",
];

const BLOCK_PIECES = [
  ...PIECES.filter((piece) => piece !== "`"),
  "|",
  "|",
  "\\|",
  "\n> ",
  ">",
  "\n- ",
  "-",
  "\n---",
  "***",
  "\n\n",
  "\n| a | b |\n|---|---|\n",
  "\n|---|---|\n|",
];

/** Each text of the parts, one per line. */
const shownIn = (parts: readonly Prose[]): string =>
  parts
    .map((part) => {
      switch (part.kind) {
        case "quote":
          return shownIn(part.parts);
        case "table":
          return [part.head, ...part.rows].flat().map(wordsOf).join("\n");
        case "line":
          return "";
        default:
          return wordsOf("lines" in part ? part.lines.join("\n") : part.text);
      }
    })
    .join("\n");

/** The same numbers in each run. */
function* numbers(seed: number) {
  for (let state = seed; ;) {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    yield state / 2 ** 32;
  }
}

const NAMES = /w\d+w|\w+\.example/g;

/** The made-up words and hosts that show less often than they are written. */
function lostIn(text: string, shown: string) {
  const left: string[] = shown.match(NAMES) ?? [];

  return (text.match(NAMES) ?? []).filter((name) => {
    const at = left.indexOf(name);
    left.splice(at, at < 0 ? 0 : 1);

    return at < 0;
  });
}

test("made-up mixes lose no word and link only to what is written", () => {
  const random = numbers(392);
  const below = (end: number) => Math.floor((random.next().value ?? 0) * end);
  let links = 0;

  for (let run = 0; run < 20_000; run += 1) {
    const text = Array.from({ length: 2 + below(14) }, (_, at) =>
      below(3) === 0 ? `w${at}w` : PIECES[below(PIECES.length)],
    ).join("");
    const shown = wordsOf(text);
    assert.deepEqual(lostIn(text, shown), [], text);

    for (const address of addressesIn(text)) {
      links += 1;
      assert.ok(text.includes(address), text);
      const host = /^https:\/\/([a-z\d.-]+)(?=[/?#]|$|:\d)/.exec(address)?.[1];
      assert.equal(new URL(address).hostname, host, text);
      const behind = text.slice(text.indexOf(address) + address.length);
      assert.ok(address.slice(8).includes("/") || !behind.startsWith("://"), text);
    }
  }

  assert.ok(links > 1_000, `${links} links`);
});

test("made-up mixes with tables, quotes and lines lose no word", () => {
  const random = numbers(393);
  const below = (end: number) => Math.floor((random.next().value ?? 0) * end);
  const seen = new Set<string>();

  for (let run = 0; run < 20_000; run += 1) {
    const text = Array.from({ length: 2 + below(18) }, (_, at) =>
      below(3) === 0 ? `w${at}w` : BLOCK_PIECES[below(BLOCK_PIECES.length)],
    ).join("");
    const parts = proseOf(text);
    const shown = shownIn(parts);
    assert.deepEqual(lostIn(text, shown), [], text);
    parts.forEach(({ kind }) => seen.add(kind));
  }

  assert.ok(["table", "quote", "line"].every((kind) => seen.has(kind)));
});

test.for([
  ["an address that is no link", "[here](http://example.org/a)", "here (http://example.org/a)"],
  ["a file", "[src/a.rs](src/a.rs)", "src/a.rs"],
  ["a hidden character in an address", "[a](b&#x202E;c)", "a (b&#x202E;c)"],
] as const)("%s is readable text", ([, text, words]) => {
  assert.deepEqual(inlineOf(text), [{ kind: "text", text: words }]);
});

test("the indent of the first line stays", () => {
  const text = "    one\n    two";
  assert.deepEqual(proseOf(text), [{ kind: "text", text }]);
  assert.deepEqual(proseOf(`a\r\n\r\n${text}`).at(-1), { kind: "text", text });
});

test.for([
  ["*", [{ kind: "text", text: "*" }]],
  [
    "a\n\n*",
    [
      { kind: "text", text: "a" },
      { kind: "text", text: "*" },
    ],
  ],
  ["- a\n- *", [{ kind: "bullets", lines: ["a", "*"] }]],
  ["- a\n- -", [{ kind: "bullets", lines: ["a", "-"] }]],
  ["> -", [{ kind: "quote", parts: [{ kind: "text", text: "-" }] }]],
  ["1. *", [{ kind: "numbers", lines: ["*"], start: 1 }]],
  [
    "* a\n*",
    [
      { kind: "bullets", lines: ["a"] },
      { kind: "text", text: "*" },
    ],
  ],
] as const)("a mark at the end of %j is no empty entry", ([text, parts]) => {
  assert.deepEqual(proseOf(text), parts);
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
  ">",
  "> a\n",
  "---\n",
  "| a | b |\n|---|---|\n",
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
    { kind: "numbers", lines: ["b", "c"], start: 1, depth: 1 },
    { kind: "numbers", lines: ["d"], start: 2 },
    { kind: "bullets", lines: ["e"], depth: 1 },
    { kind: "numbers", lines: ["f"], start: 3 },
  ]);
});

test.for(["[1]: https://a.example", "a\n===", "a | b", "| a | b |\n|---|", "a\n--"])(
  "%j stays text",
  (text) => {
    assert.deepEqual(proseOf(text), [{ kind: "text", text }]);
  },
);

test("a table keeps its sides, its escaped bars and each cell", () => {
  const text = "| a | b | c |\n|:--|:-:|--:|\n| x \\| y | `z` |\n| 1 | 2 | 3 | four |\n|";

  assert.deepEqual(proseOf(`One:\n${text}`), [
    { kind: "text", text: "One:" },
    {
      kind: "table",
      head: ["a", "b", "c"],
      sides: ["left", "center", "right"],
      rows: [
        ["x | y", "`z`"],
        ["1", "2", "3", "four"],
      ],
    },
  ]);
});

test("a quote holds parts of its own", () => {
  assert.deepEqual(proseOf("> a\n> - b\n>   - c\n>\n> > d\n>\n> ```\n> e\n> ```\n\nf"), [
    {
      kind: "quote",
      parts: [
        { kind: "text", text: "a" },
        { kind: "bullets", lines: ["b"] },
        { kind: "bullets", lines: ["c"], depth: 1 },
        { kind: "quote", parts: [{ kind: "text", text: "d" }] },
        { kind: "code", text: "e" },
      ],
    },
    { kind: "text", text: "f" },
  ]);
});

test("a line under text leaves the text as it is", () => {
  assert.deepEqual(proseOf("a\n---\nb\n\n***\nc"), [
    { kind: "text", text: "a" },
    { kind: "line" },
    { kind: "text", text: "b" },
    { kind: "line" },
    { kind: "text", text: "c" },
  ]);
});

/** The kinds on the page, with those in the last quote. */
function looksOf(parts: readonly Prose[]): string {
  const last = parts.at(-1);
  const kinds = parts.map(({ kind }) => kind).join(" ");

  return last?.kind === "quote" && last.parts.length > 0
    ? `${kinds}(${looksOf(last.parts)})`
    : kinds;
}

test.for([
  "| a | b |\n|---|:-:|\n| 1 | 2 |\n| 3 | 4 |\n---\n",
  "a | b\n--- | ---\n1 | 2\n\nc",
  "a\n| b | c |\n| --- | --- |\n| 1 | 2 |",
  "> a\n> b\n\nc",
  "> a\n>\n> - b\n> - c",
  "> | a | b |\n> |---|---|\n> | 1 | 2 |",
  "a\n\n---\n\nb",
  "a\n---\nb",
  "- a\n- b\n\n---\n",
  "- a\n- b\n---\n",
  "> a\n---\nb",
  "- a | b\n---\n",
  "***a***\n\n***\nb",
])("%j changes its look at most once in each line while it arrives", (text) => {
  const changes = new Map<number, string[]>();

  for (let end = 1; end <= text.length; end += 1) {
    const lines = text.slice(0, end).split("\n");
    const looks = changes.get(lines.length) ?? [];
    const look = looksOf(proseOf(lines.join("\n")));
    const isNew = looks.at(-1) !== look && !/^[> ]*$/.test(lines.at(-1) ?? "");
    changes.set(lines.length, isNew ? [...looks, look] : looks);
  }

  for (const [row, looks] of changes) {
    assert.ok(looks.length <= 2, `line ${row}: ${looks.join(" > ")}`);
  }
});

test("a list that is too deep for the parser stays text", () => {
  const text = `${"- ".repeat(60)}end`;
  assert.deepEqual(proseOf(text), [{ kind: "text", text }]);
});
