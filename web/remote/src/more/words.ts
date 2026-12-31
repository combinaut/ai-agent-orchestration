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

export function safetyProblem(state: SafetyLoad): boolean {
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

export const moreHasProblem = (
  machine: MachineSnapshot | undefined,
  machinePaused: boolean,
  safety: SafetyLoad,
): boolean => machineProblem(machine, machinePaused) || safetyProblem(safety);

export function machineSummary(list: MachineSnapshot | undefined, paused: boolean): string {
  if (!list || paused || list.status.kind === "Stale") {
    return "AI usage, Mac health, watchers";
  }

  if (list.status.kind === "Unavailable") {
    return "Machine data unavailable";
  }

  if (machineProblem(list, paused)) {
    return "Needs attention";
  }

  return "AI usage, Mac health, watchers";
}

export function safetySummary(state: SafetyLoad): string {
  if (state.kind === "Failed") {
    return "Safety data unavailable";
  }

  if (safetyProblem(state)) {
    return "Needs attention";
  }

  return "Devices, session, activity log";
}
