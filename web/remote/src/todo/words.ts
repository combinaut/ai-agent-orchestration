import { atLastUpdate } from "#app/kit/time.ts";
import type { StuckReason } from "#app/types/StuckReason.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoKind } from "#app/types/TodoKind.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";

const KINDS = {
  Merge: { label: "Merge to approve", band: 3 },
  Question: { label: "Question", band: 0 },
  Stuck: { label: "Stuck agent" },
} as const satisfies Record<TodoKind["kind"], { label: string; band?: number }>;

const REASONS = {
  Waiting: "Waiting",
  Blocked: "Blocked",
  Error: "Error",
  ArchitectIdle: "Idle",
  Unreadable: "Status unreadable",
} as const satisfies Record<StuckReason["kind"], string>;

const STUCK_BANDS = {
  Waiting: 8,
  Blocked: 8,
  Error: 15,
  ArchitectIdle: 8,
  Unreadable: 8,
} as const satisfies Record<StuckReason["kind"], number>;

const TIMED = new Set<StuckReason["kind"]>(["Waiting", "ArchitectIdle"]);
const HOUR = 60;
const DAY = 24 * HOUR;

export const labelOf = (item: TodoItem) => KINDS[item.kind.kind].label;

export const stuckBand = (reason: StuckReason) => STUCK_BANDS[reason.kind];

export const bandOf = (item: TodoItem) =>
  item.kind.kind === "Stuck" ? stuckBand(item.kind.data.reason) : KINDS[item.kind.kind].band;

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

/** The short facts below the owner of a row. */
export function hintsOf({ kind, reminder_due }: TodoItem): string[] {
  const hints = reminder_due ? ["Reminder due"] : [];

  if (kind.kind === "Merge") {
    return [...hints, kind.data.pr_label];
  }

  if (kind.kind === "Stuck") {
    return [...hints, stuckText(kind.data.reason, kind.data.minutes)];
  }

  return [...hints, ...answerHints(kind.data)];
}

type Question = Extract<TodoKind, { kind: "Question" }>["data"];

function answerHints({ choices, in_pane, queued }: Question): string[] {
  const count = choices.length === 1 ? "1 choice" : `${choices.length} choices`;

  return [
    ...(choices.length > 0 ? [count] : []),
    ...(in_pane ? ["Answer in pane on Mac"] : []),
    ...(queued ? ["Answer queued on Mac"] : []),
  ];
}

export const sectionsOf = ({ merges, questions, stuck }: TodoSnapshot) =>
  [
    { title: "Merges to approve", items: merges },
    { title: "Questions", items: questions },
    { title: "Stuck agents", items: stuck },
  ].filter(({ items }) => items.length > 0);

export const itemsOf = ({ merges, questions, stuck }: TodoSnapshot) => [
  ...merges,
  ...questions,
  ...stuck,
];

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
