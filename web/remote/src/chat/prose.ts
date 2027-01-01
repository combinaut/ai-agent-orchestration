export type Prose =
  | { kind: "heading" | "text" | "code"; text: string }
  | { kind: "bullets"; lines: string[] }
  | { kind: "numbers"; lines: string[]; start: number };

export interface Inline {
  kind: "text" | "bold" | "code" | "link";
  text: string;
}

const HEADING = /^#{1,6} +(.+)$/;
const BULLET = /^ {0,3}[-*] +(.+)$/;
const NUMBER = /^ {0,3}(\d{1,6})[.)] +(.+)$/;
const FENCE = /^ {0,3}```/;
const PARTS = /`([^`\n]+)`|\*\*([^*\n]+)\*\*|(?<!\w)https:\/\//g;
const SCHEME = /^https?:\/\//i;
/** The longest scheme that SCHEME finds. */
const SCHEME_SIZE = "https://".length;
const ENDS_LINK = /[\s<>"'`|]/;
/** Behind one of these, another address is a part of the first. */
const TAKES_ADDRESS = new Set("/=?&#:");
const OPENERS = new Map([
  [")", "("],
  ["]", "["],
]);
const AFTER_LINK = new Set(".,;:!?([}*”’…»");
const HIDDEN = /(?![\t\n])\p{Cc}|[\u061C\u200B\u200E\u200F\u202A-\u202E\u2060-\u2069\uFEFF]/gu;

/** Shows each character that turns or hides text as a mark. */
export const visible = (text: string) => text.replaceAll("\r\n", "\n").replace(HIDDEN, "\uFFFD");

/** Reads the few forms that agents write. Everything else stays text. */
export function proseOf(text: string): Prose[] {
  const parts: Prose[] = [];
  let isNew = true;
  let isCode = false;

  for (const line of text.replaceAll("\r\n", "\n").split("\n")) {
    if (FENCE.test(line)) {
      isCode = !isCode;
      isNew = true;
    } else if (isCode) {
      addText(parts, { kind: "code", text: line }, isNew);
      isNew = false;
    } else if (line.trim() === "") {
      isNew = true;
    } else {
      addLine(parts, line, isNew);
      isNew = false;
    }
  }

  return parts;
}

function addText(parts: Prose[], next: { kind: "text" | "code"; text: string }, isNew: boolean) {
  const last = parts.at(-1);

  if (!isNew && last?.kind === next.kind) {
    last.text += `\n${next.text}`;
  } else {
    parts.push(next);
  }
}

function addLine(parts: Prose[], line: string, isNew: boolean) {
  const heading = HEADING.exec(line)?.[1];
  const bullet = BULLET.exec(line)?.[1];
  const [, number, entry] = NUMBER.exec(line) ?? [];

  if (heading) {
    parts.push({ kind: "heading", text: heading });
  } else if (bullet) {
    addEntry(parts, { kind: "bullets", lines: [bullet] }, isNew);
  } else if (number && entry) {
    addEntry(parts, { kind: "numbers", lines: [entry], start: Number(number) }, isNew);
  } else {
    addText(parts, { kind: "text", text: line }, isNew);
  }
}

type List = Extract<Prose, { lines: string[] }>;

const isRestart = (last: List, next: List) =>
  last.kind === "numbers" &&
  next.kind === "numbers" &&
  last.start + last.lines.length !== next.start;

function addEntry(parts: Prose[], next: List, isNew: boolean) {
  const last = parts.at(-1);
  const isSame = last && "lines" in last && last.kind === next.kind;

  if (isSame && !(isNew && isRestart(last, next))) {
    last.lines.push(...next.lines);
  } else {
    parts.push(next);
  }
}

export function inlineOf(text: string): Inline[] {
  const line = visible(text);
  const parts: Inline[] = [];
  let end = 0;
  PARTS.lastIndex = 0;

  for (let match = PARTS.exec(line); match; match = PARTS.exec(line)) {
    const [whole, code, bold] = match;
    add(parts, { kind: "text", text: line.slice(end, match.index) });

    if (code !== undefined) {
      add(parts, { kind: "code", text: code });
    } else if (bold !== undefined) {
      add(parts, { kind: "bold", text: bold });
    } else {
      PARTS.lastIndex = endOfAddress(line, match.index + whole.length);
      const address = line.slice(match.index, PARTS.lastIndex);
      add(parts, { kind: isLink(address) ? "link" : "text", text: address });
    }

    end = PARTS.lastIndex;
  }

  add(parts, { kind: "text", text: line.slice(end) });

  return parts;
}

function add(parts: Inline[], next: Inline) {
  const last = parts.at(-1);

  if (next.kind === "text" && last?.kind === "text") {
    last.text += next.text;
  } else if (next.text !== "") {
    parts.push(next);
  }
}

function endOfAddress(text: string, from: number) {
  let end = boundOf(text, from);

  while (end > from && AFTER_LINK.has(text.charAt(end - 1))) {
    end -= 1;
  }

  return end;
}

/** Brackets that the address opens itself stay in it. */
function boundOf(text: string, from: number) {
  const opened: number[] = [];

  for (let at = from; at < text.length; at += 1) {
    const bound = isEnd(text, at) ? at : boundOfBracket(text, at, opened);

    if (bound !== undefined) {
      return bound;
    }
  }

  return text.length;
}

/** Keeps the places of the open brackets in `opened`. */
function boundOfBracket(text: string, at: number, opened: number[]) {
  const mark = text.charAt(at);
  const opener = OPENERS.get(mark);

  if (mark === "(" || mark === "[") {
    opened.push(at);
  }

  if (opener === undefined) {
    return undefined;
  }

  const start = opened.pop();

  if (start === undefined || text[start] !== opener) {
    return at;
  }

  // The brackets hold the text of the next Markdown link.
  return text.startsWith("](", at) ? start : undefined;
}

const isEnd = (text: string, at: number) =>
  ENDS_LINK.test(text.charAt(at)) ||
  (SCHEME.test(text.slice(at, at + SCHEME_SIZE)) && !TAKES_ADDRESS.has(text.charAt(at - 1)));

/** The visible text is the whole destination. */
function isLink(text: string) {
  if (!/^[!-~]+$/.test(text) || !URL.canParse(text)) {
    return false;
  }

  const { protocol, username, password } = new URL(text);

  return protocol === "https:" && username === "" && password === "";
}
