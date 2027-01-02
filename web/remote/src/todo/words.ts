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

/** Short stuck detail shown beside the owner name. */
export function noteOf({ kind }: TodoItem): string[] {
  return kind.kind === "Stuck" ? [stuckText(kind.data.reason, kind.data.minutes)] : [];
}

/** Active decision cards come from questions and merges, with a due reminder first. */
export function activeOf({ questions, merges }: TodoSnapshot): TodoItem[] {
  const items = [...questions, ...merges];
  const due = items.find(({ reminder_due }) => reminder_due);

  return due ? [due, ...items.filter((item) => item !== due)] : items;
}

export const laterOf = ({ later }: TodoSnapshot): TodoItem[] => later ?? [];

export const orderedOf = (list: TodoSnapshot): TodoItem[] => [...activeOf(list), ...list.stuck];

/** Deferred items do not count toward the open dot. */
export const openCount = (list: TodoSnapshot) =>
  list.merges.length + list.questions.length + list.stuck.length + list.omitted;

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
