import { atLastUpdate } from "#app/kit/time.ts";
import type { Sign } from "#app/kit/marks.ts";
import type { AgentGroup } from "#app/types/AgentGroup.ts";
import type { AgentRow } from "#app/types/AgentRow.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { AgentState } from "#app/types/AgentState.ts";
import type { AiFamily } from "#app/types/AiFamily.ts";
import type { Role } from "#app/types/Role.ts";

export type StateDot = "ok" | "warn" | "err" | "idle";
export type FamilyShape = "claude" | "codex" | "gemini" | "pi" | "other";

export function taskOf(row: AgentRow): string | undefined {
  const text = row.task?.trim();

  return text ? text : undefined;
}

const STATES = {
  Working: { label: "Working", dot: "ok" },
  Waiting: { label: "Waiting for answer", dot: "warn" },
  Error: { label: "Error", dot: "err" },
  Done: { label: "Done", dot: "idle" },
  Idle: { label: "Idle", dot: "idle" },
  Unknown: { label: "Status unknown", dot: "idle" },
} as const satisfies Record<AgentState["kind"], { label: string; dot: StateDot }>;

export const SIGNS: Record<StateDot, Sign> = {
  ok: "work",
  warn: "asks",
  err: "fail",
  idle: "calm",
};

const FAMILIES = {
  Claude: { label: "Claude", tone: "ai-claude", shape: "claude" },
  Codex: { label: "Codex", tone: "ai-codex", shape: "codex" },
  Gemini: { label: "Gemini", tone: "ai-gemini", shape: "gemini" },
  Pi: { label: "Pi", tone: "ai-pi", shape: "pi" },
  Cursor: { label: "Cursor", tone: "ai-other", shape: "other" },
  Unknown: { label: "Unknown AI", tone: "ai-other", shape: "other" },
} as const satisfies Record<
  Exclude<AiFamily["kind"], "Other">,
  { label: string; tone: string; shape: FamilyShape }
>;

const FIXED_ROLES = {
  Coordinator: "Coordinator",
  Architect: "Architect",
} as const satisfies Record<Exclude<Role["kind"], "Worker">, string>;

export const bandOf = ({ band }: AgentRow) => Math.min(Math.max(0, band), 15);

export const stateOf = (state: AgentState) => STATES[state.kind];

export const isWorking = ({ state }: AgentRow) => state.kind === "Working";

export const isDone = ({ state }: AgentRow) => state.kind === "Done";

/** The word at the end of a row. A worker waits for its architect, the others for you. */
export function rowWord({ role, state }: AgentRow): string {
  if (state.kind === "Waiting") {
    return role.kind === "Worker" ? "Waiting" : "Asks you";
  }

  return stateOf(state).label;
}

export function familyOf(family: AiFamily): { label: string; tone: string; shape: FamilyShape } {
  if (family.kind === "Other") {
    return { label: family.data, tone: "ai-other", shape: "other" };
  }

  return FAMILIES[family.kind];
}

export const modelText = (model: string | null) => model ?? "Model unknown";

export const aiText = (row: AgentRow) => `${familyOf(row.family).label} · ${modelText(row.model)}`;

export function barText(row: AgentRow): string {
  const family = familyOf(row.family).label;
  const model = row.model?.replace(/^claude-/, "").trim();
  if (!model) {
    return family;
  }
  if (model.startsWith(`${family} `)) {
    return model;
  }

  return `${family} · ${model}`;
}

export function roleText({ role, owner_name }: AgentRow): string {
  if (role.kind === "Worker") {
    return owner_name ? `Worker of ${owner_name}` : "Worker";
  }

  return FIXED_ROLES[role.kind];
}

export const groupRows = ({ architect, workers }: AgentGroup): AgentRow[] => [
  ...(architect ? [architect] : []),
  ...workers,
];

export const isFilled = (rows: AgentRow[]): rows is [AgentRow, ...AgentRow[]] => rows.length > 0;

export const rowsOf = ({ coordinator, groups, others }: AgentsSnapshot): AgentRow[] => [
  ...(coordinator ? [coordinator] : []),
  ...groups.flatMap(groupRows),
  ...others,
];

/** The one agent of that name. Two of the same name are none. */
export function agentNamed(name: string, agents?: AgentsSnapshot): AgentRow | undefined {
  const [agent, ...more] = agents ? rowsOf(agents).filter((row) => row.name === name) : [];

  return more.length === 0 ? agent : undefined;
}

/** The one agent in that seat, if the list is whole. */
export function agentInSeat(seat: string, agents: AgentsSnapshot): AgentRow | undefined {
  const [agent, ...more] = rowsOf(agents).filter((row) => row.seat === seat);

  return more.length === 0 && agents.omitted === 0 ? agent : undefined;
}

export function emptyTitle(list: AgentsSnapshot, paused = false): string | undefined {
  if (rowsOf(list).length > 0 || list.omitted > 0) {
    return undefined;
  }

  switch (list.status.kind) {
    case "Live": {
      return paused ? atLastUpdate("No agents running", list.captured_utc) : "No agents running";
    }
    case "Stale":
    case "Unavailable": {
      return "Herdr unavailable";
    }
  }
}
