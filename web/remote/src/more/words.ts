import { capitalize } from "#app/kit/text.ts";
import type { SafetyLoad } from "#app/safety/words.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";

const elevated = (item: { bar: { level: { kind: string } } | null }) =>
  item.bar !== null && item.bar.level.kind !== "Normal";

const liveMachineProblem = (list: MachineSnapshot) =>
  list.failures.length > 0 ||
  list.watchers.kind === "Stale" ||
  list.usage.some(elevated) ||
  list.host.some(elevated);

export function machineProblem(list: MachineSnapshot | undefined, paused: boolean): boolean {
  if (!list || paused) {
    return false;
  }

  switch (list.status.kind) {
    case "Stale": {
      return false;
    }
    case "Unavailable": {
      return true;
    }
    case "Live": {
      return liveMachineProblem(list);
    }
  }
}

export function safetyProblem(state: SafetyLoad, paused: boolean): boolean {
  if (paused) {
    return false;
  }

  switch (state.kind) {
    case "Loading": {
      return false;
    }
    case "Failed": {
      return true;
    }
    case "Loaded": {
      return state.data.log === null || state.data.log.full;
    }
  }
}

interface Limited {
  name: string;
  bar: { level: { kind: string } } | null;
}

/** What is wrong on the Mac, the worst first. */
function problemsOf({ failures, watchers, usage, host }: MachineSnapshot): string[] {
  const limited: Limited[] = [
    ...host.map(({ label, bar }) => ({ name: label, bar })),
    ...usage.map(({ provider, bar }) => ({ name: provider, bar })),
  ];
  const namesAt = (kind: string) => [
    ...new Set(limited.filter(({ bar }) => bar?.level.kind === kind).map(({ name }) => name)),
  ];

  return [
    ...namesAt("Over").map((name) => `${name} over its limit`),
    ...(watchers.kind === "Stale" ? ["watchers stale"] : []),
    ...(failures.length > 0 ? ["some data missing"] : []),
    ...namesAt("Warn").map((name) => `${name} near its limit`),
  ];
}

function problemText(list: MachineSnapshot): string {
  const problems = problemsOf(list);
  const more = problems.length > 2 ? `, +${problems.length - 2} more` : "";

  return capitalize(`${problems.slice(0, 2).join(", ")}${more}`);
}

export function machineSummary(list: MachineSnapshot | undefined, paused: boolean): string {
  if (!list || paused || list.status.kind === "Stale") {
    return "AI usage, Mac health, watchers";
  }

  if (list.status.kind === "Unavailable") {
    return "Machine data unavailable";
  }

  if (machineProblem(list, paused)) {
    return problemText(list);
  }

  return "AI usage, Mac health, watchers";
}

export function safetySummary(state: SafetyLoad, paused: boolean): string {
  if (!paused && state.kind === "Failed") {
    return "Safety data unavailable";
  }

  if (state.kind === "Loaded" && safetyProblem(state, paused)) {
    return state.data.log ? "The log is full" : "The log cannot be read";
  }

  return "Devices, session, activity log";
}
