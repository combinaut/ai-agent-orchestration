import MarkdownIt, { type Token } from "markdown-it";

export interface Inline {
  kind: "text" | "bold" | "code" | "link";
  text: string;
}

const HIDDEN = /(?![\t\n])\p{Cc}|[\u061C\u200B\u200E\u200F\u202A-\u202E\u2060-\u2069\uFEFF]/gu;
const SCHEME = /(?<!\w)https:/gi;
/** What stands before such an end is a user and not the host. */
const ENDS_USER = /[^\s/]*@/y;

/** The forms that are off stay text, as they are written. */
const markdown = new MarkdownIt().disable([
  "autolink",
  "entity",
  "escape",
  "newline",
  "strikethrough",
]);
markdown.normalizeLink = (address) => address;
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
  private label = "";
  private readonly readers = new Map<string, (token: Token) => void>([
    ["text", ({ content }) => this.addWords(content)],
    ["code_inline", ({ content }) => this.addCode(content)],
    ["strong_open", () => (this.kind = "bold")],
    ["strong_close", () => (this.kind = "text")],
    ["link_open", (token) => this.open(token)],
    ["link_close", () => this.link && this.addTarget(this.label, this.link)],
    ["image", (token) => this.addPicture(token)],
  ]);

  read(tokens: Token[]) {
    for (const token of tokens) {
      const reader = this.readers.get(token.type);

      if (reader) {
        reader(token);
      } else {
        this.add(this.kind, token.markup);
      }
    }
  }

  private open(token: Token) {
    this.link = token;
    this.label = "";
  }

  private addCode(text: string) {
    this.label += text;
    this.add("code", text);
  }

  /** A picture is its words and its address. Nothing loads. */
  private addPicture(token: Token) {
    this.read(token.children ?? []);
    this.addTarget(token.content, token);
  }

  /** The whole address stands behind the words that link to it. */
  private addTarget(label: string, token: Token) {
    const target = visible(String(token.attrGet("href") ?? token.attrGet("src") ?? ""));
    const title = token.attrGet("title");
    const behind = title ? ` "${visible(String(title))}"` : "";
    const isHttps = isLink(target);

    if ((isHttps ? this.parts.at(-1)?.text : label) === target) {
      this.add("text", behind);
    } else {
      this.add("text", " (");
      this.add(isHttps ? "link" : "text", target);
      this.add("text", `${behind})`);
    }
  }

  /** Bars separate the cells of a table. */
  private addWords(text: string) {
    this.label += text;

    for (const [at, cell] of text.split("|").entries()) {
      this.add(this.kind, at > 0 ? "|" : "");
      this.addCell(cell);
    }
  }

  private addCell(text: string) {
    let end = 0;

    for (const { index } of text.matchAll(SCHEME)) {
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
  const size = markdown.linkify.testSchemaAt(text, "https:", from);
  const address = text.slice(start, from + size);
  ENDS_USER.lastIndex = from + size;

  return size > 0 && !ENDS_USER.test(text) && isLink(address) ? address : "";
}

/** The visible text is the whole destination. */
function isLink(text: string) {
  if (!/^[!-~]+$/.test(text) || !URL.canParse(text)) {
    return false;
  }

  const { protocol, username, password } = new URL(text);

  return protocol === "https:" && username === "" && password === "";
}
