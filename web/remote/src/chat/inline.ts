import MarkdownIt, { type Token } from "markdown-it";

export interface Inline {
  kind: "text" | "bold" | "code" | "link";
  text: string;
}

const HIDDEN = /(?![\t\n])\p{Cc}|[\u061C\u200B\u200E\u200F\u202A-\u202E\u2060-\u2069\uFEFF]/gu;
const SCHEME = /(?<!\w)https:\/\//g;
/** A host with a dot, maybe a port, and no second `://` before the path. */
const ADDRESS = /^https:\/\/(?![^/]*:\/\/)((?:[a-z\d-]+\.)+[a-z\d-]+)(?::\d+)?([/?#][!-~]*)?$/i;
/** What stands behind a host alone and makes it a part of another one. */
const GOES_ON = /^(?:%|[^\s/]*@|[^\s/<>()[\]{}"'`]*:\/\/)/;

/** The forms that are off stay text, as they are written. */
const markdown = new MarkdownIt().disable([
  "autolink",
  "entity",
  "escape",
  "newline",
  "strikethrough",
]);
markdown.normalizeLink = (address) => address;
const { parseLinkDestination } = markdown.helpers;
markdown.helpers.parseLinkDestination = (text, start, max) => {
  const target = parseLinkDestination(text, start, max);
  const written = text.slice(start, target.pos);

  return { ...target, str: written.startsWith("<") ? written.slice(1, -1) : written };
};
// Names and addresses hold underscores, so these mark nothing.
markdown.inline.ruler.before("emphasis", "underscore", (state, silent) => {
  if (state.src[state.pos] !== "_") {
    return false;
  }

  state.pending += silent ? "" : "_";
  state.pos += 1;

  return true;
});

/** Shows each character that turns or hides text as a mark. */
export const visible = (text: string) => text.replaceAll("\r\n", "\n").replace(HIDDEN, "\uFFFD");

export function inlineOf(text: string): Inline[] {
  const line = new Line();

  for (const { children } of markdown.parseInline(visible(text), {})) {
    line.read(children ?? []);
  }

  return line.parts;
}

/** Builds the parts of one text from its tokens. */
class Line {
  readonly parts: Inline[] = [];
  private kind: "text" | "bold" = "text";
  private link?: Token;
  /** The words of the open link. */
  private label?: Line;
  private readonly isLabel: boolean;
  private readonly readers = new Map<string, (token: Token) => void>([
    ["text", ({ content }) => this.addWords(content)],
    ["code_inline", ({ content }) => this.add("code", content)],
    ["strong_open", () => (this.kind = "bold")],
    ["strong_close", () => (this.kind = "text")],
    ["image", (token) => this.addTarget(this.labelOf(token.children ?? []), token)],
  ]);

  constructor(isLabel = false) {
    this.isLabel = isLabel;
  }

  read(tokens: Token[]) {
    for (const token of tokens) {
      if (token.type === "link_open") {
        this.link = token;
        this.label = this.labelOf([]);
      } else if (token.type === "link_close") {
        this.close();
      } else {
        (this.label ?? this).readOne(token);
      }
    }
  }

  private readOne(token: Token) {
    const reader = this.readers.get(token.type);

    if (reader) {
      reader(token);
    } else {
      this.add(this.kind, token.markup);
    }
  }

  /** The words of a link or a picture. No address in them is a link. */
  private labelOf(tokens: Token[]) {
    const label = new Line(true);
    label.kind = this.kind;
    label.read(tokens);

    return label;
  }

  private close() {
    const { label, link } = this;
    this.label = undefined;

    if (label && link) {
      this.addTarget(label, link);
    }
  }

  /** The whole address stands behind the words that link to it. Nothing loads. */
  private addTarget({ parts }: Line, token: Token) {
    const target = String(token.attrGet(token.type === "image" ? "src" : "href"));
    const title = token.attrGet("title");
    const behind = title ? ` "${visible(String(title))}"` : "";
    const kind = !this.isLabel && isLink(target) ? "link" : "text";
    const isSame = parts.map(({ text }) => text).join("") === target;
    const words = isSame && kind === "link" ? [{ kind, text: target } as const] : parts;
    words.forEach((part) => this.add(part.kind, part.text));

    if (isSame) {
      this.add("text", behind);
    } else {
      this.add("text", " (");
      this.add(kind, target);
      this.add("text", `${behind})`);
    }
  }

  /** Bars separate the cells of a table. */
  private addWords(text: string) {
    for (const [at, cell] of text.split("|").entries()) {
      this.add(this.kind, at > 0 ? "|" : "");
      this.addCell(cell);
    }
  }

  private addCell(text: string) {
    let end = 0;

    for (const { index } of this.isLabel ? [] : text.matchAll(SCHEME)) {
      const address = index < end ? "" : addressAt(text, index);

      if (address !== "") {
        this.add(this.kind, text.slice(end, index));
        this.add("link", address);
        end = index + address.length;
      }
    }

    this.add(this.kind, text.slice(end));
  }

  private add(kind: Inline["kind"], text: string) {
    const last = this.parts.at(-1);

    if (last?.kind === kind && (kind === "text" || kind === "bold")) {
      last.text += text;
    } else if (text !== "") {
      this.parts.push({ kind, text });
    }
  }
}

/** The link that starts here, or nothing. */
function addressAt(text: string, start: number) {
  const from = start + "https:".length;
  const end = from + markdown.linkify.testSchemaAt(text, "https:", from);
  const address = text.slice(start, end);

  return isLink(address, text.slice(end)) ? address : "";
}

/** Decides for every kind of link. The visible text is the whole destination. */
function isLink(address: string, behind = "") {
  const [, host = "", path] = ADDRESS.exec(address) ?? [];
  const isWhole = path !== undefined || !GOES_ON.test(behind);

  return isWhole && isWritten(address) && host !== "" && hostOf(address) === host.toLowerCase();
}

/** No character of it is an escape or an entity. */
const isWritten = (address: string) => markdown.utils.unescapeAll(address) === address;
const hostOf = (address: string) => (URL.canParse(address) ? new URL(address).hostname : "");
