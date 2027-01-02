import type { AgentRow } from "#app/types/AgentRow.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";

export const coord: AgentRow = {
  id: "coord-1",
  seat: "seat-coord-1",
  name: "Coordinator",
  role: { kind: "Coordinator" },
  owner_name: null,
  state: { kind: "Working" },
  family: { kind: "Claude" },
  model: "claude-opus-4-6",
  band: 7,
  task: "Watching two architects",
};

export const harbor: AgentRow = {
  id: "arch-1",
  seat: "seat-arch-1",
  name: "Harbor",
  role: { kind: "Architect" },
  owner_name: null,
  state: { kind: "Working" },
  family: { kind: "Claude" },
  model: "claude-opus-4-6",
  band: 3,
  task: "Keeping the theme on tab change",
};

export const tide: AgentRow = {
  id: "work-1",
  seat: "seat-work-1",
  name: "tide",
  role: { kind: "Worker" },
  owner_name: "Harbor",
  state: { kind: "Waiting" },
  family: { kind: "Codex" },
  model: "gpt-5.4",
  band: 3,
  task: "Waiting for a date picker choice",
};

export const scout: AgentRow = {
  id: "work-2",
  seat: "seat-work-2",
  name: "scout",
  role: { kind: "Worker" },
  owner_name: "Harbor",
  state: { kind: "Error" },
  family: { kind: "Gemini" },
  model: "gemini-3.1-pro",
  band: 3,
  task: "Checking image upload tests",
};

export const meadow: AgentRow = {
  id: "arch-2",
  seat: "seat-arch-2",
  name: "Meadow",
  role: { kind: "Architect" },
  owner_name: null,
  state: { kind: "Idle" },
  family: { kind: "Pi" },
  model: null,
  band: 0,
};

export const lone: AgentRow = {
  id: "other-1",
  seat: "seat-other-1",
  name: "stray",
  role: { kind: "Worker" },
  owner_name: null,
  state: { kind: "Done" },
  family: { kind: "Other", data: "Kiro" },
  model: "kiro-1",
  band: 14,
};

export const empty: AgentsSnapshot = {
  rev: 1,
  captured_utc: 1_767_180_000,
  status: { kind: "Live" },
  coordinator: null,
  groups: [],
  others: [],
  omitted: 0,
  order_degraded: false,
};

export const full: AgentsSnapshot = {
  ...empty,
  coordinator: coord,
  groups: [
    { band: 3, architect: harbor, workers: [tide, scout] },
    { band: 0, architect: meadow, workers: [] },
  ],
  others: [lone],
};
