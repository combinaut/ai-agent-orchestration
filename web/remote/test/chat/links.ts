const ONE = "https://one.example/a";
const TWO = "https://two.example/b";
const THREE = "https://three.example/c";

/** A text, the words it shows and its links. The label of a link is its target. */
type Row = readonly [text: string, words: string, links: readonly string[]];

const plain = (text: string): Row => [text, text, []];

export const LINKS: readonly Row[] = [
  // Two links side by side.
  [`[one](${ONE})[two](${TWO})`, `one (${ONE})two (${TWO})`, [ONE, TWO]],
  [`[one](${ONE}) and [two](${TWO})`, `one (${ONE}) and two (${TWO})`, [ONE, TWO]],
  [`[one](<${ONE}>)[two](<${TWO}>)`, `one (${ONE})two (${TWO})`, [ONE, TWO]],
  [`[one](${ONE} "One")[two](${TWO})`, `one (${ONE} "One")two (${TWO})`, [ONE, TWO]],
  [`(${ONE})(${TWO})`, `(${ONE})(${TWO})`, [ONE, TWO]],
  [`[${ONE}][${TWO}]`, `[${ONE}][${TWO}]`, [ONE, TWO]],
  [`<${ONE}><${TWO}>`, `<${ONE}><${TWO}>`, [ONE, TWO]],
  [`|${ONE}|${TWO}|`, `|${ONE}|${TWO}|`, [ONE, TWO]],
  [`${ONE}—${TWO}`, `${ONE}—${TWO}`, [ONE, TWO]],
  // A bare address before Markdown.
  [`${ONE}[two](${TWO})`, `${ONE}two (${TWO})`, [ONE, TWO]],
  [`${ONE}![two](${TWO})`, `${ONE}two (${TWO})`, [ONE, TWO]],
  [`${ONE}[second site](${TWO})`, `${ONE}second site (${TWO})`, [ONE, TWO]],
  [`${ONE}![a photo](${TWO})`, `${ONE}a photo (${TWO})`, [ONE, TWO]],
  [
    `https://one.example[read more](${TWO})`,
    `https://one.exampleread more (${TWO})`,
    ["https://one.example", TWO],
  ],
  // An address in a label is text.
  [`[${ONE}](${TWO})`, `${ONE} (${TWO})`, [TWO]],
  [`[![one](${ONE})](${TWO})`, `one (${ONE}) (${TWO})`, [TWO]],
  [`![see [one](${ONE})](${TWO})`, `see one (${ONE}) (${TWO})`, [TWO]],
  [`[![see [one](${ONE})](${TWO})](${THREE})`, `see one (${ONE}) (${TWO}) (${THREE})`, [THREE]],
  // A label that equals the address.
  [`[${ONE}](${ONE})`, ONE, [ONE]],
  [`[\`${ONE}\`](${ONE})`, ONE, [ONE]],
  [`[**${ONE}**](${ONE})`, ONE, [ONE]],
  [`[\`${ONE}\`](${ONE} "One")`, `${ONE} "One"`, [ONE]],
  [`[\`${ONE}\`](${TWO})`, `${ONE} (${TWO})`, [TWO]],
  // Joined addresses with a path are one address.
  [ONE + TWO, ONE + TWO, [ONE + TWO]],
  [`${ONE},${TWO}`, `${ONE},${TWO}`, [`${ONE},${TWO}`]],
  [`${ONE}(${TWO})`, `${ONE}(${TWO})`, [`${ONE}(${TWO})`]],
  [`${ONE},http://two.example/b`, `${ONE},http://two.example/b`, [`${ONE},http://two.example/b`]],
  // Joined hosts are none.
  plain("https://one.examplehttps://two.example"),
  plain("https://one.examplehttps://two.example/b"),
  ["https://one.example:https://two.example/b", "https://one.example:https://two.example/b", [TWO]],
  ["[a](https://one.examplehttps://two.example)", "a (https://one.examplehttps://two.example)", []],
  [
    "[a](https://one.example?b=https://two.example)",
    "a (https://one.example?b=https://two.example)",
    [],
  ],
  // The written text has to start with https:// and a normal host.
  ["[here](https:evil.example/a)", "here (https:evil.example/a)", []],
  ["[here](https:/evil.example/a)", "here (https:/evil.example/a)", []],
  ["[here](https:///evil.example/a)", "here (https:///evil.example/a)", []],
  ["[here](https:\\\\evil.example/a)", "here (https:\\\\evil.example/a)", []],
  ["[here](https&#58;//evil.example/a)", "here (https&#58;//evil.example/a)", []],
  ["[here](https://one&#46;example/a)", "here (https://one&#46;example/a)", []],
  ["[here](https://127.1/a)", "here (https://127.1/a)", []],
  ["[here](https://localhost/a)", "here (https://localhost/a)", []],
  ["[here](https://[2001:db8::1]/a)", "here (https://[2001:db8::1]/a)", []],
  ["[here](https://one.example:99999/a)", "here (https://one.example:99999/a)", []],
  [
    "[here](https://one.example%2eevil.example/a)",
    "here (https://one.example%2eevil.example/a)",
    [],
  ],
  ["[GitHub](https://github.com@evil.example/x)", "GitHub (https://github.com@evil.example/x)", []],
  ["[here](http://one.example)", "here (http://one.example)", []],
  ["[here](//one.example/a)", "here (//one.example/a)", []],
  ["[here](https://exämple.org/a)", "here (https://exämple.org/a)", []],
  ["[here](https://one.example/&#x202E;gpj)", "here (https://one.example/&#x202E;gpj)", []],
  plain("[here](javascript:alert(1))"),
  plain("https:evil.example/a"),
  plain("HTTPS:evil"),
  plain("http://one.example"),
  plain("https://github.com@evil.example/x"),
  plain("https://github.com:443@evil.example/x"),
  plain("https://one.example%2eevil.example/a"),
  plain("https://exämple.org/a"),
  plain("https://one.example/ä"),
  plain("https://"),
  plain("xhttps://one.example"),
  // Words and marks around an address.
  [
    "See [here](https://one.example/a?b=1).",
    "See here (https://one.example/a?b=1).",
    ["https://one.example/a?b=1"],
  ],
  [
    "[Yahoo!](https://one.example/Yahoo!).",
    "Yahoo! (https://one.example/Yahoo!).",
    ["https://one.example/Yahoo!"],
  ],
  ["https://one.example:8443/a.", "https://one.example:8443/a.", ["https://one.example:8443/a"]],
  ["Go to https://one.example.", "Go to https://one.example.", ["https://one.example"]],
  ["**https://one.example/a**", ONE, [ONE]],
  ["*https://one.example/a*", `*${ONE}*`, [ONE]],
];

/** Each of these is one address. */
export const WHOLE = [
  "https://first.example/a(b)",
  "https://en.wikipedia.org/wiki/Java_(programming_language)",
  "https://first.example/a?list[]=1&list[]=2",
  "https://first.example/a[0]",
  "https://first.example/_a_/__init__.py",
  "https://first.example/go?to=https://second.example/b",
  "https://first.example/web/2020/https://second.example/b",
];
