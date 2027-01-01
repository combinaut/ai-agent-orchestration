import type { Sign } from "#app/kit/marks.ts";
import { atLastUpdate } from "#app/kit/time.ts";
import type { StuckReason } from "#app/types/StuckReason.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoKind } from "#app/types/TodoKind.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";

const REASONS = {
  Waiting: "Waiting",
  Blocked: "Blocked",
  Error: "Error",
  ArchitectIdle: "Idle",
  Unreadable: "Status unreadable",
} as const satisfies Record<StuckReason["kind"], string>;

const STUCK_SIGNS = {
  Waiting: "stuck",
  Blocked: "stuck",
  Error: "fail",
  ArchitectIdle: "stuck",
  Unreadable: "stuck",
} as const satisfies Record<StuckReason["kind"], Sign>;

const TIMED = new Set<StuckReason["kind"]>(["Waiting", "ArchitectIdle"]);
const HOUR = 60;
const DAY = 24 * HOUR;

export const stuckSign = (reason: StuckReason) => STUCK_SIGNS[reason.kind];

function age(minutes: number): string {
  if (minutes < 1) {
    return "now";
  }

  if (minutes < HOUR) {
    return `${minutes}m`;
  }

  return minutes < DAY ? `${Math.floor(minutes / HOUR)}h` : `${Math.floor(minutes / DAY)}d`;
}

export function stuckText(reason: StuckReason, minutes: number | null): string {
  const label = REASONS[reason.kind];

  return minutes !== null && TIMED.has(reason.kind) ? `${label} ${age(minutes)}` : label;
}

const ASKS = {
  Merge: "wants to merge",
  Question: "asks",
  Stuck: "is stuck",
} as const satisfies Record<TodoKind["kind"], string>;

/** The list shows the title, which can be cut. */
export const wholeText = ({ title, text }: TodoItem) => text ?? title;

export const fromText = ({ kind, owner }: TodoItem) => `${owner} ${ASKS[kind.kind]}`;

/** The short facts behind the name of who asks. Only a row says here that the answer is queued. */
export function noteOf({ kind, reminder_due }: TodoItem, inRow = false): string[] {
  return [
    ...(kind.kind === "Stuck" ? [stuckText(kind.data.reason, kind.data.minutes)] : []),
    ...(inRow && kind.kind === "Question" && kind.data.queued ? ["Answer queued"] : []),
    ...(reminder_due ? ["Reminder due"] : []),
  ];
}

/** Where the item is settled. */
export function macText({ kind }: TodoItem): string {
  if (kind.kind === "Merge") {
    return "Approve on your Mac";
  }

  if (kind.kind === "Stuck") {
    return "Look at it on your Mac";
  }

  if (kind.data.queued) {
    return "Answer queued on Mac";
  }

  return kind.data.in_pane ? "Answer in pane on Mac" : "Answer on your Mac";
}

export const itemsOf = ({ merges, questions, stuck }: TodoSnapshot) => [
  ...merges,
  ...questions,
  ...stuck,
];

/** The first reminder that is due comes first, then the order of the Mac. */
export function orderedOf(list: TodoSnapshot): TodoItem[] {
  const items = itemsOf(list);
  const due = items.find(({ reminder_due }) => reminder_due);

  return due ? [due, ...items.filter((item) => item !== due)] : items;
}

/** Snoozed items are not counted. */
export const openCount = (list: TodoSnapshot) => itemsOf(list).length + list.omitted;

export const isStale = ({ status, failures }: TodoSnapshot) =>
  status.kind !== "Live" || failures.length > 0;

export function emptyTitle(list: TodoSnapshot, paused = false): string | undefined {
  if (openCount(list) > 0) {
    return undefined;
  }

  if (isStale(list)) {
    return "To-do list unavailable";
  }

  return paused
    ? atLastUpdate("Nothing needed you", list.captured_utc)
    : "Nothing needs you right now";
}
