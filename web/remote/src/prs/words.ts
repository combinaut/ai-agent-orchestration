import { atLastUpdate } from "#app/kit/time.ts";
import type { Sign } from "#app/kit/marks.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { PrsStatus } from "#app/types/PrsStatus.ts";
import type { PrState } from "#app/types/PrState.ts";

export const PR_SETUP = "Set pr.author in orch settings to list open PRs.";

const LIVE_STATUS = {
  Live: true,
  Stale: false,
  Unavailable: false,
  Unconfigured: false,
} as const satisfies Record<PrsStatus["kind"], boolean>;

const STATES = {
  ChecksFailing: { label: "Checks failing", sign: "fail" },
  ChangesRequested: { label: "Changes requested", sign: "fail" },
  UnresolvedThreads: { label: "Comments open", sign: "asks" },
  ApprovedOldHead: { label: "Approved (old head)", sign: "asks" },
  Approved: { label: "Approved", sign: "okay" },
  InReview: { label: "In review", sign: "calm" },
} as const satisfies Record<PrState["kind"], { label: string; sign: Sign }>;

export const stateOf = (state: PrState) => STATES[state.kind];

export const isFresh = (list: PrsSnapshot, paused = false): boolean =>
  !paused && LIVE_STATUS[list.status.kind] && list.unreadable === 0 && list.failures.length === 0;

export const signFor = (item: PrItem, fresh: boolean): Sign =>
  fresh ? stateOf(item.state).sign : "calm";

/** Approved, reviewed and defended. */
export const isReady = ({ state, gate }: PrItem) =>
  state.kind === "Approved" && gate.review && gate.defense;

/** The rows as the screen shows them, the ready ones first. */
export const orderedOf = ({ items }: PrsSnapshot): PrItem[] => [
  ...items.filter(isReady),
  ...items.filter((item) => !isReady(item)),
];

export function statusOf(item: PrItem): string {
  if (isReady(item)) {
    return "Ready to merge";
  }

  if (item.state.kind === "ChecksFailing" && item.failures.length > 0) {
    return item.failures.length === 1 ? "1 check failed" : `${item.failures.length} checks failed`;
  }

  return stateOf(item.state).label;
}

const names = new Intl.ListFormat("en");

/** What is done and what is left before the merge. */
export const stepsOf = ({ failures, gate }: PrItem): { text: string; sign: Sign }[] => [
  ...(failures.length > 0
    ? [{ text: `${names.format(failures)} failed`, sign: "fail" } as const]
    : []),
  gate.review ? { text: "Reviewed", sign: "okay" } : { text: "Not reviewed yet", sign: "calm" },
  gate.defense ? { text: "Defended", sign: "okay" } : { text: "Not defended yet", sign: "calm" },
];

export const gatesOf = ({ gate }: PrItem): string[] => [
  ...(gate.review ? ["Reviewed"] : []),
  ...(gate.defense ? ["Defended"] : []),
];

export const refOf = ({ repo, number }: PrItem) => `${repo}#${number}`;

/** The numbers of two repositories can be the same. */
export const hasManyRepos = ({ items }: PrsSnapshot) =>
  new Set(items.map(({ repo }) => repo)).size > 1;

export function emptyTitle(list: PrsSnapshot, paused = false): string | undefined {
  switch (list.status.kind) {
    case "Unconfigured": {
      return "Pull requests not set up";
    }
    case "Unavailable": {
      return "Pull requests unavailable";
    }
    case "Stale": {
      return list.items.length === 0 ? "Pull requests unavailable" : undefined;
    }
    case "Live": {
      return liveEmptyTitle(list, paused);
    }
  }
}

function liveEmptyTitle(list: PrsSnapshot, paused: boolean): string | undefined {
  if (list.items.length > 0 || list.omitted > 0) {
    return undefined;
  }

  if (list.unreadable > 0 || list.failures.length > 0) {
    return "Pull requests unavailable";
  }

  return paused
    ? atLastUpdate("No open pull requests", list.captured_utc)
    : "No open pull requests";
}

export function emptyText(list: PrsSnapshot): string {
  switch (list.status.kind) {
    case "Unconfigured": {
      return PR_SETUP;
    }
    case "Unavailable":
    case "Stale": {
      return "Check the Mac or refresh in a moment.";
    }
    case "Live": {
      return list.unreadable === 0 && list.failures.length === 0
        ? "CI and the sweep are checked again at the merge."
        : "Check the Mac or refresh in a moment.";
    }
  }
}
