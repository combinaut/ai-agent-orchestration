import type { AgentRowWithTask } from "#app/agents/words.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";

export const coord: AgentRowWithTask = {
  id: "coord-1",
  name: "Coordinator",
  role: { kind: "Coordinator" },
  owner_name: null,
  state: { kind: "Working" },
  family: { kind: "Claude" },
  model: "claude-opus-4-6",
  band: 7,
  task: "Watching two architects",
};

export const harbor: AgentRowWithTask = {
  id: "arch-1",
  name: "Harbor",
  task: "Reviewing the release plan",
  role: { kind: "Architect" },
  owner_name: null,
  state: { kind: "Working" },
  family: { kind: "Claude" },
  model: "claude-opus-4-6",
  band: 3,
  task: "Keeping the theme on tab change",
};

export const tide: AgentRowWithTask = {
  id: "work-1",
  name: "tide",
  task: "Building the date picker",
  role: { kind: "Worker" },
  owner_name: "Harbor",
  state: { kind: "Waiting" },
  family: { kind: "Codex" },
  model: "gpt-5.4",
  band: 3,
  task: "Waiting for a date picker choice",
};

export const scout: AgentRowWithTask = {
  id: "work-2",
  name: "scout",
  role: { kind: "Worker" },
  owner_name: "Harbor",
  state: { kind: "Error" },
  family: { kind: "Gemini" },
  model: "gemini-3.1-pro",
  band: 3,
  task: "Checking image upload tests",
};

export const meadow: AgentRowWithTask = {
  id: "arch-2",
  name: "Meadow",
  role: { kind: "Architect" },
  owner_name: null,
  state: { kind: "Idle" },
  family: { kind: "Pi" },
  model: null,
  band: 0,
};

export const lone: AgentRowWithTask = {
  id: "other-1",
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
