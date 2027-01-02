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
const AGE_UNIT: Record<string, number> = {
  s: 1 / 60,
  sec: 1 / 60,
  m: 1,
  min: 1,
  mins: 1,
  h: HOUR,
  hr: HOUR,
  hrs: HOUR,
  hour: HOUR,
  hours: HOUR,
  d: DAY,
  day: DAY,
  days: DAY,
  w: 7 * DAY,
  wk: 7 * DAY,
};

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

function parseAgeText(raw: string): number | undefined {
  if (raw === "now") {
    return 0;
  }

  const parsed = /^(\d+)\s*([a-z]+)$/.exec(raw);
  const scale = parsed?.[2] ? AGE_UNIT[parsed[2]] : undefined;

  return parsed?.[1] && scale !== undefined ? Number(parsed[1]) * scale : undefined;
}

/** Parses elapsed age in minutes for newest-first sorting; untimed items sort last. */
export function ageMinutes(item: TodoItem): number {
  const raw = item.age?.trim().toLowerCase();
  const fromTextAge = raw ? parseAgeText(raw) : undefined;

  if (fromTextAge !== undefined) {
    return fromTextAge;
  }

  return item.kind.kind === "Stuck" && item.kind.data.minutes !== null
    ? item.kind.data.minutes
    : Infinity;
}

const byAge = (items: TodoItem[]): TodoItem[] =>
  items.toSorted((a, b) => ageMinutes(a) - ageMinutes(b));

/** The big first card: due reminder if any, else the newest open question, else newest merge. */
export function heroOf({ questions, merges }: TodoSnapshot): TodoItem | undefined {
  const due = byAge([...questions, ...merges]).find(({ reminder_due }) => reminder_due);

  return due ?? byAge(questions)[0] ?? byAge(merges)[0];
}

/** Remaining entries (questions, merges, stuck) mixed and sorted newest first. */
export function restOf(list: TodoSnapshot): TodoItem[] {
  const first = heroOf(list);
  const all = [...list.questions, ...list.merges, ...list.stuck];

  return byAge(first ? all.filter((item) => item !== first) : all);
}

export const laterOf = ({ later }: TodoSnapshot): TodoItem[] => later ?? [];

export function orderedOf(list: TodoSnapshot): TodoItem[] {
  const first = heroOf(list);

  return first ? [first, ...restOf(list)] : restOf(list);
}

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
