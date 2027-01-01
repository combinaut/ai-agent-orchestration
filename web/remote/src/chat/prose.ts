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
const PARTS = /`([^`\n]+)`|\*\*([^*\n]+)\*\*|(?<!\w)https:\/\/[^\s<>"'`]+/g;
const AFTER_LINK = new Set(".,;:!?)]}*”’…»");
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

  for (const match of line.matchAll(PARTS)) {
    const part = partOf(match);
    add(parts, { kind: "text", text: line.slice(end, match.index) });
    add(parts, part);
    end = match.index + (part.kind === "link" ? part.text.length : match[0].length);
  }

  add(parts, { kind: "text", text: line.slice(end) });

  return parts;
}

function partOf([whole, code, bold]: RegExpExecArray): Inline {
  if (code !== undefined) {
    return { kind: "code", text: code };
  }

  if (bold !== undefined) {
    return { kind: "bold", text: bold };
  }

  const address = addressOf(whole);

  return isLink(address) ? { kind: "link", text: address } : { kind: "text", text: whole };
}

function add(parts: Inline[], next: Inline) {
  const last = parts.at(-1);

  if (next.kind === "text" && last?.kind === "text") {
    last.text += next.text;
  } else if (next.text !== "") {
    parts.push(next);
  }
}

/** A closing parenthesis that the address opens itself stays in it. */
const isAfterLink = (mark: string, unopened: number) =>
  AFTER_LINK.has(mark) && (mark !== ")" || unopened > 0);

function addressOf(text: string) {
  let end = text.length;
  let unopened = text.split(")").length - text.split("(").length;

  while (isAfterLink(text[end - 1] ?? "", unopened)) {
    unopened -= text[end - 1] === ")" ? 1 : 0;
    end -= 1;
  }

  return text.slice(0, end);
}

/** The visible text is the whole destination. */
function isLink(text: string) {
  if (!/^[!-~]+$/.test(text) || !URL.canParse(text)) {
    return false;
  }

  const { protocol, username, password } = new URL(text);

  return protocol === "https:" && username === "" && password === "";
}
