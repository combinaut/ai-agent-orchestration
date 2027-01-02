import { blockParser, type Table } from "#app/chat/markdown.ts";
import type { Token } from "markdown-it";

export type Prose =
  | { kind: "heading" | "text" | "code"; text: string }
  | { kind: "bullets"; lines: string[]; depth?: number }
  | { kind: "numbers"; lines: string[]; start: number; depth?: number }
  | ({ kind: "table" } & Table)
  | { kind: "quote"; parts: Prose[] }
  | { kind: "line" };

type Reader = (parts: Prose[], tokens: Token[], at: number) => void;

const DEEPEST = 100;
const markdown = blockParser(DEEPEST);

const readers = new Map<string, Reader>([
  ["list_item_open", addEntry],
  ["inline", addText],
  [
    "fence",
    (parts, tokens, at) =>
      parts.push({ kind: "code", text: tokens[at]?.content.replace(/\n$/, "") ?? "" }),
  ],
  ["hr", (parts) => parts.push({ kind: "line" })],
  [
    "table",
    (parts, tokens, at) => parts.push({ kind: "table", ...(tokens[at]?.meta?.["table"] as Table) }),
  ],
]);

/** Reads the few forms that agents write. Everything else stays text. */
export function proseOf(text: string): Prose[] {
  const tokens = markdown.parse(text, {});
  const lines = text.split(/\r\n?|\n/);

  if (tokens.some(({ level }) => level >= DEEPEST - 1)) {
    return [{ kind: "text", text }];
  }

  for (const [at, token] of tokens.entries()) {
    // The parser trims the first line of a paragraph.
    if (token.level === 1 && token.map && typeAt(tokens, at - 1) === "paragraph_open") {
      token.content = lines
        .slice(...token.map)
        .join("\n")
        .trimEnd();
    }
  }

  const parts = partsOf(tokens);
  const mark = /(?:^|[\s>])([-*+])$/.exec(text)?.[1];

  return mark ? withMark(parts, mark) : parts;
}

function partsOf(tokens: Token[]): Prose[] {
  const parts: Prose[] = [];

  for (let at = 0; at < tokens.length; at += 1) {
    const token = tokens[at];

    if (token?.type === "blockquote_open") {
      const end = tokens.findIndex(
        ({ type, level }, index) =>
          index > at && type === "blockquote_close" && level === token.level,
      );
      parts.push({ kind: "quote", parts: partsOf(tokens.slice(at + 1, end)) });
      at = end;
    } else if (token) {
      readers.get(token.type)?.(parts, tokens, at);
    }
  }

  return parts;
}

/** A mark at the end may become bold text or a line, so it is no empty entry. */
function withMark(parts: Prose[], mark: string) {
  const last = parts.at(-1);

  if (last?.kind === "quote") {
    withMark(last.parts, mark);
  } else if (last?.kind === "bullets" && last.lines.at(-1) === "") {
    last.lines.pop();

    if (last.lines.length === 0) {
      parts.pop();
    }

    addMark(parts, mark);
  }

  return parts;
}

/** It stands in the empty entry around it, or alone. */
function addMark(parts: Prose[], mark: string) {
  const before = parts.at(-1);

  if (before && "lines" in before && before.lines.at(-1) === "") {
    before.lines[before.lines.length - 1] = mark;
  } else {
    parts.push({ kind: "text", text: mark });
  }
}

const typeAt = (tokens: Token[], at: number) => tokens[at]?.type;

function addText(parts: Prose[], tokens: Token[], at: number) {
  const text = tokens[at]?.content ?? "";
  const last = parts.at(-1);
  const isHeading = typeAt(tokens, at - 1) === "heading_open";

  if (!isHeading && typeAt(tokens, at - 2) === "list_item_open" && last && "lines" in last) {
    last.lines[last.lines.length - 1] = text;
  } else {
    parts.push({ kind: isHeading ? "heading" : "text", text });
  }
}

/** How deep the list of an entry is nested in its quote. Each list and each entry is one level. */
const depthOf = ({ level }: Token, [first]: Token[]) =>
  (level - 1 - (first?.level ?? 0)) / 2 || undefined;

/** The list before this entry, if the entry belongs to it. */
function listBefore(parts: Prose[], tokens: Token[], at: number) {
  const last = parts.at(-1);
  const token = tokens[at];

  if (!token || !last || !("lines" in last)) {
    return undefined;
  }

  const isSame = token.info
    ? last.kind === "numbers" && goesOn(last.start + last.lines.length, tokens, at)
    : last.kind === "bullets" && last.depth === depthOf(token, tokens);

  return isSame ? last : undefined;
}

/** The inline token after paragraph_open fills the entry. */
function addEntry(parts: Prose[], tokens: Token[], at: number) {
  const before = listBefore(parts, tokens, at);
  const token = tokens[at];

  if (before) {
    before.lines.push("");
  } else if (token) {
    const depth = depthOf(token, tokens);
    const list = { lines: [""], ...(depth && { depth }) };
    parts.push(
      token.info
        ? { kind: "numbers", start: Number(token.info), ...list }
        : { kind: "bullets", ...list },
    );
  }
}

/** Entries with a blank line between them go on only with the next number. */
function goesOn(next: number, tokens: Token[], at: number) {
  const isSameList =
    typeAt(tokens, at - 1) === "list_item_close" && typeAt(tokens, at - 2) !== "ordered_list_close";
  const isTight = tokens[at + 1]?.hidden !== false;

  return isSameList && (isTight || Number(tokens[at]?.info) === next);
}
