import MarkdownIt, { type Token } from "markdown-it";

export type Prose =
  | { kind: "heading" | "text" | "code"; text: string }
  | { kind: "bullets"; lines: string[]; depth?: number }
  | { kind: "numbers"; lines: string[]; start: number; depth?: number };

type Reader = (parts: Prose[], tokens: Token[], at: number) => void;

/** The parser drops what is nested deeper. */
const DEEPEST = 100;

/** The forms that are off stay text, as they are written. */
const markdown = new MarkdownIt({ maxNesting: DEEPEST }).disable([
  "blockquote",
  "code",
  "inline",
  "lheading",
  "reference",
  "table",
]);

const readers = new Map<string, Reader>([
  ["list_item_open", addEntry],
  ["inline", addText],
  [
    "fence",
    (parts, tokens, at) =>
      parts.push({ kind: "code", text: tokens[at]?.content.replace(/\n$/, "") ?? "" }),
  ],
  ["hr", (parts, tokens, at) => parts.push({ kind: "text", text: tokens[at]?.markup ?? "" })],
]);

/** Reads the few forms that agents write. Everything else stays text. */
export function proseOf(text: string): Prose[] {
  const tokens = markdown.parse(text, {});
  const parts: Prose[] = [];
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

    readers.get(token.type)?.(parts, tokens, at);
  }

  return /(?:^|\s)\*$/.test(text) ? withStar(parts) : parts;
}

/** A star at the end may become bold text, so it is no empty entry. */
function withStar(parts: Prose[]) {
  const list = parts.at(-1);

  if (list?.kind === "bullets" && list.lines.at(-1) === "") {
    list.lines.pop();

    if (list.lines.length === 0) {
      parts.pop();
    }

    const before = parts.at(-1);

    if (before && "lines" in before && before.lines.at(-1) === "") {
      before.lines[before.lines.length - 1] = "*";
    } else {
      parts.push({ kind: "text", text: "*" });
    }
  }

  return parts;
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

/** How deep the list of an entry is nested. Each list and each entry is one level. */
const depthOf = ({ level }: Token) => (level > 1 ? (level - 1) / 2 : undefined);

/** The list before this entry, if the entry belongs to it. */
function listBefore(parts: Prose[], tokens: Token[], at: number) {
  const last = parts.at(-1);
  const token = tokens[at];

  if (!token || !last || !("lines" in last)) {
    return undefined;
  }

  const isSame = token.info
    ? last.kind === "numbers" && goesOn(last.start + last.lines.length, tokens, at)
    : last.kind === "bullets" && last.depth === depthOf(token);

  return isSame ? last : undefined;
}

/** The inline token after paragraph_open fills the entry. */
function addEntry(parts: Prose[], tokens: Token[], at: number) {
  const before = listBefore(parts, tokens, at);
  const token = tokens[at];

  if (before) {
    before.lines.push("");
  } else if (token) {
    const depth = depthOf(token);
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
