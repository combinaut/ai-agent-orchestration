import type { BarLevel } from "#app/types/BarLevel.ts";
import type { HostMetric } from "#app/types/HostMetric.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import type { UsageRow } from "#app/types/UsageRow.ts";
import type { WatcherHealth } from "#app/types/WatcherHealth.ts";

export type WatcherDot = "ok" | "warn" | "idle";

export type MachineItem =
  | { kind: "usage"; id: string; title: string; row: UsageRow }
  | { kind: "host"; id: string; title: string; metric: HostMetric }
  | { kind: "watchers"; id: string; title: string; watchers: WatcherHealth };

const BAR_TONES = {
  Normal: "",
  Warn: "bar-warn",
  Over: "bar-over",
} as const satisfies Record<BarLevel["kind"], string>;

export const barTone = (level: BarLevel) => BAR_TONES[level.kind];

export function isStale({ status }: MachineSnapshot): boolean {
  switch (status.kind) {
    case "Live": {
      return false;
    }
    case "Stale":
    case "Unavailable": {
      return true;
    }
  }
}

export function updatedOf(list: MachineSnapshot): number | undefined {
  switch (list.status.kind) {
    case "Live": {
      return list.captured_utc;
    }
    case "Stale": {
      return list.status.data.last_ok_utc;
    }
    case "Unavailable": {
      return undefined;
    }
  }
}

export function watcherText(health: WatcherHealth, stale: boolean): string {
  switch (health.kind) {
    case "Unavailable": {
      return "No watcher readings yet.";
    }
    case "Fresh": {
      return stale ? "Last known fresh" : "All fresh";
    }
    case "Disabled": {
      return "Watchers disabled";
    }
    case "Stale": {
      return health.data.length === 0 ? "Some watchers stale" : `Stale: ${health.data.join(", ")}`;
    }
  }
}

export function watcherDot(health: WatcherHealth, stale: boolean): WatcherDot | undefined {
  switch (health.kind) {
    case "Fresh": {
      return stale ? undefined : "ok";
    }
    case "Disabled": {
      return "idle";
    }
    case "Stale": {
      return "warn";
    }
    case "Unavailable": {
      return undefined;
    }
  }
}

export function itemsOf(list: MachineSnapshot): MachineItem[] {
  if (list.status.kind === "Unavailable") {
    return [];
  }

  return [
    ...list.usage.map((row) => ({
      kind: "usage" as const,
      id: `usage:${row.id}`,
      title: `${row.provider} · ${row.window_label}`,
      row,
    })),
    ...list.host.map((metric) => ({
      kind: "host" as const,
      id: `host:${metric.id}`,
      title: metric.label,
      metric,
    })),
    {
      kind: "watchers" as const,
      id: "watchers",
      title: "Background watchers",
      watchers: list.watchers,
    },
  ];
}

export function activeRunsText({ active_slots, slots_omitted }: MachineSnapshot): string {
  if (active_slots.length === 0) {
    return slots_omitted > 0 ? `+${slots_omitted} more` : "";
  }

  const extra = slots_omitted > 0 ? ` · +${slots_omitted} more` : "";

  return `${active_slots.join(", ")}${extra}`;
}

export function emptyTitle(list: MachineSnapshot): string | undefined {
  switch (list.status.kind) {
    case "Unavailable": {
      return "Machine data unavailable";
    }
    case "Live":
    case "Stale": {
      return undefined;
    }
  }
}
