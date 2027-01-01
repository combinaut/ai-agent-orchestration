import { visible } from "#app/chat/inline.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import type { ChatKind } from "#app/types/ChatKind.ts";

type Run = "work" | "events";

/** One thing said, or a run of work steps or events. */
export interface Block {
  id: string;
  item: ChatItem;
  run?: Run;
  steps?: ChatItem[];
  parts?: ChatItem[];
}

export interface DiffLine {
  text: string;
  tone: "head" | "add" | "cut" | "same";
}

const RUNS: Partial<Record<ChatKind, Run>> = {
  Command: "work",
  Output: "work",
  Diff: "work",
  Event: "events",
};

export function blocksOf(items: readonly ChatItem[]): Block[] {
  const blocks: Block[] = [];

  for (const item of items) {
    const last = blocks.at(-1);
    const run = RUNS[item.kind];

    if (!run) {
      addMessage(blocks, item);
    } else if (last?.steps && last.run === run) {
      last.steps.push(item);
    } else {
      blocks.push({ id: item.id, item, run, steps: [item] });
    }
  }

  for (const block of blocks) {
    block.steps &&= pairedOf(block.steps);
  }

  return blocks;
}

/** Item ids are the record offset and the index within that record. */
const recordOf = ({ id }: ChatItem) => id.replace(/^([0-9]+)-[0-9]+$/, "$1");

function addMessage(blocks: Block[], item: ChatItem) {
  const last = blocks.at(-1);
  if (
    last &&
    last.item.kind === item.kind &&
    ["Owner", "Unknown", "Agent"].includes(item.kind) &&
    recordOf(last.item) === recordOf(item)
  ) {
    (last.parts ??= [last.item]).push(item);
  } else {
    blocks.push({ id: item.id, item });
  }
}

export function linesOf(items: readonly ChatItem[]) {
  const lines: { item: ChatItem; count: number }[] = [];
  for (const item of items) {
    const last = lines.at(-1);
    if (
      last?.item.attachment === "Picture" &&
      item.attachment === "Picture" &&
      last.item.call === item.call &&
      recordOf(last.item) === recordOf(item)
    ) {
      last.count++;
    } else {
      lines.push({ item, count: 1 });
    }
  }
  return lines;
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

/** The first line of an event is its title. */
export function messageOf({ text }: ChatItem) {
  const [title = "", ...body] = visible(text).split("\n");

  return {
    title: title.trim() || "Message",
    body: body
      .join("\n")
      .replace(/^\s*\n/, "")
      .trimEnd(),
  };
}

/** An open run shows its titles inside. */
export function eventsText(events: readonly ChatItem[], isOpen: boolean): string {
  const [first] = events;

  return first && events.length === 1 && !isOpen
    ? messageOf(first).title
    : counted(events.length, "message");
}

/** Only --- and +++ lines outside a hunk name files. */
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
