import type { ChatItem } from "#app/types/ChatItem.ts";
import type { ChatKind } from "#app/types/ChatKind.ts";

/** One thing said, or a run of work steps. */
export interface Block {
  id: string;
  item: ChatItem;
  steps?: ChatItem[];
}

export interface DiffLine {
  text: string;
  tone: "head" | "add" | "cut" | "same";
}

const STEPS: ReadonlySet<ChatKind> = new Set(["Command", "Output", "Diff"]);

export function blocksOf(items: readonly ChatItem[]): Block[] {
  const blocks: Block[] = [];

  for (const item of items) {
    const last = blocks.at(-1);

    if (!STEPS.has(item.kind)) {
      blocks.push({ id: item.id, item });
    } else if (last?.steps) {
      last.steps.push(item);
    } else {
      blocks.push({ id: item.id, item, steps: [item] });
    }
  }

  for (const block of blocks) {
    block.steps &&= pairedOf(block.steps);
  }

  return blocks;
}

/** Puts the results of a call behind the first step of that call. */
function pairedOf(steps: readonly ChatItem[]): ChatItem[] {
  return [
    ...Map.groupBy(steps, ({ call, id }) => (call === null ? `id ${id}` : `call ${call}`)),
  ].flatMap(([, group]) => group);
}

const counted = (count: number, word: string) => `${count} ${word}${count === 1 ? "" : "s"}`;

export function stepsText(steps: readonly ChatItem[]): string {
  const count = (kind: ChatKind) => steps.filter((step) => step.kind === kind).length;
  const commands = count("Command");
  const changes = count("Diff");
  const parts = [
    ...(commands > 0 ? [`Ran ${counted(commands, "command")}`] : []),
    ...(changes > 0 ? [counted(changes, "change")] : []),
  ];

  return parts.length > 0 ? parts.join(", ") : counted(count("Output"), "output");
}

/** Lines before the first hunk of a file name it. */
export function diffLines(diff: string): DiffLine[] {
  let isInHunk = false;

  return diff.split("\n").map((text) => {
    isInHunk = text.startsWith("@@") || (isInHunk && !text.startsWith("diff --git "));

    return { text, tone: toneOf(text, isInHunk) };
  });
}

function toneOf(text: string, isInHunk: boolean): DiffLine["tone"] {
  if (text.startsWith("@@") || (!isInHunk && /^(?:---|\+\+\+) /.test(text))) {
    return "head";
  }

  if (text.startsWith("+")) {
    return "add";
  }

  return text.startsWith("-") ? "cut" : "same";
}
