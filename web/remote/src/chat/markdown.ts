import MarkdownIt, { type StateBlock } from "markdown-it";

export type Side = "left" | "center" | "right" | undefined;

export interface Table {
  head: string[];
  sides: Side[];
  /** A row may have fewer or more cells than the head. */
  rows: string[][];
}

type Rule = ReturnType<StateBlock["md"]["block"]["ruler"]["getRules"]>[number];

const SIDES: readonly Side[] = ["left", "center", "right"];

/** The forms that are off stay text, as they are written. */
const OFF = ["code", "inline", "lheading", "reference"];

/** Reads the blocks of a text. The parser drops what is nested deeper than `maxNesting`. */
export function blockParser(maxNesting: number) {
  const markdown = new MarkdownIt({ maxNesting }).disable(OFF);
  const { ruler } = markdown.block;
  ruler.at("table", tableRule(ruleOf("table")), { alt: ["paragraph", "reference"] });
  ruler.at("hr", lineRule(ruleOf("hr")), { alt: ["paragraph", "reference", "blockquote", "list"] });

  return markdown;
}

/** A rule of the parser by its name. */
function ruleOf(name: string): Rule {
  const { ruler } = new MarkdownIt().block;
  ruler.enableOnly(name);
  const [rule] = ruler.getRules("");

  if (!rule) {
    throw new Error(`markdown-it has no rule ${name}`);
  }

  return rule;
}

const lineAt = ({ src, bMarks, eMarks, tShift }: StateBlock, line: number) =>
  src.slice((bMarks[line] ?? 0) + (tShift[line] ?? 0), eMarks[line]);

/** Puts one token in place of all tokens of a table. The parser drops cells beyond the head. */
function tableRule(table: Rule): Rule {
  return (state, start, ...[end, silent]) => {
    const from = state.tokens.length;
    const isTable = table(state, start, end, silent);

    if (isTable && !silent) {
      const tokens = state.tokens.splice(from);
      const sides = tokens
        .filter(({ type }) => type === "th_open")
        .map((token) => SIDES.find((side) => token.attrGet("style") === `text-align:${side}`));
      const [head = [], ...rows] = tokens
        .filter(({ type }) => type === "tr_open")
        .map(({ map }) => cellsOf(lineAt(state, map?.[0] ?? start)))
        .filter((cells) => cells.length > 0);
      state.push("table", "table", 0).meta = { table: { head, sides, rows } satisfies Table };
    }

    return isTable;
  };
}

/** A bar behind a backslash is a part of its cell. */
function cellsOf(line: string) {
  const cells = line.trim().split(/(?<!\\)\|/);

  if (cells[0] === "") {
    cells.shift();
  }

  if (cells.at(-1) === "") {
    cells.pop();
  }

  return cells.map((cell) => cell.replaceAll("\\|", "|").trim());
}

/** Marks at the end of a text that still arrives may become bold text, a line or a table. */
function lineRule(line: Rule): Rule {
  return (state, start, ...[end, silent]) => {
    const isLast = state.eMarks[start] === state.src.length;
    const text = isLast ? lineAt(state, start).trimEnd() : "";

    if (isBehind(state, start) && silent && text === "--") {
      return true;
    }

    return !isOpen(state, start, text) && line(state, start, end, silent);
  };
}

const isOpen = (state: StateBlock, ...[start, text]: [start: number, text: string]) =>
  /^(?:\*+|_+)$/.test(text) ||
  (/^-+$/.test(text) &&
    start > 0 &&
    !isBehind(state, start) &&
    lineAt(state, start - 1).includes("|"));

/** The line stands behind an open table, quote or list and is no part of it. */
const isBehind = ({ parentType, sCount, blkIndent }: StateBlock, line: number) =>
  parentType === "table" || parentType === "blockquote" || (sCount[line] ?? 0) < blkIndent;
