import type { HostMetric } from "#app/types/HostMetric.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import type { UsageRow } from "#app/types/UsageRow.ts";

export const claudeUsage: UsageRow = {
  id: "claude-5h",
  provider: "Claude",
  window_label: "5h window",
  value_text: "68% used",
  pace_text: "Steady pace",
  reset_utc: 1_767_266_400,
  avoided_until_utc: 1_767_352_800,
  bar: { pct: 68, level: { kind: "Normal" } },
};

export const geminiUsage: UsageRow = {
  id: "gemini-day",
  provider: "Gemini",
  window_label: "Daily",
  value_text: "92% used",
  pace_text: "Near limit",
  reset_utc: null,
  avoided_until_utc: null,
  bar: { pct: 92, level: { kind: "Warn" } },
};

export const swapMetric: HostMetric = {
  id: "swap",
  label: "Swap",
  value_text: "512 MB · warns above 1 GB",
  detail_text: "Normal pressure",
  bar: { pct: 50, level: { kind: "Normal" } },
};

export const filesMetric: HostMetric = {
  id: "files",
  label: "Open files",
  value_text: "18,400 · warns above 150,000",
  detail_text: "",
  bar: { pct: 12, level: { kind: "Normal" } },
};

export const loadMetric: HostMetric = {
  id: "load",
  label: "Load",
  value_text: "42.5 · warns above 40",
  detail_text: "5m avg 38.1",
  bar: { pct: 100, level: { kind: "Over" } },
};

export const unbarredMetric: HostMetric = {
  id: "uptime",
  label: "Uptime",
  value_text: "4 days",
  detail_text: "",
  bar: null,
};

export const empty: MachineSnapshot = {
  rev: 1,
  captured_utc: 1_767_180_000,
  status: { kind: "Live" },
  failures: [],
  usage: [],
  host: [],
  active_slots: [],
  omitted: 0,
  slots_omitted: 0,
  watchers: { kind: "Fresh" },
};

export const full: MachineSnapshot = {
  ...empty,
  usage: [claudeUsage, geminiUsage],
  host: [swapMetric, filesMetric, loadMetric, unbarredMetric],
  active_slots: ["tooling-vue2", "orch-tests"],
};
