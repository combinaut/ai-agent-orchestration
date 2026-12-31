import type { Activity } from "#app/types/Activity.ts";
import type { ActivityLog } from "#app/types/ActivityLog.ts";
import type { PairedDevice } from "#app/types/PairedDevice.ts";
import type { Safety } from "#app/types/Safety.ts";

export const LOCK_OUT = "orch remote lock-out NAME";
export const SWITCH_OFF = "orch remote off";
export const SESSION_POLICY = "5 min idle · 15 min max";
export const NEW_LOG = "On the Mac, run orch remote off, move the log away and start again.";
export const DEVICE_CAP = 8;

export type SafetyLoad =
  { kind: "Loading" } | { kind: "Failed" } | { kind: "Loaded"; data: Safety };

export type SafetyItem =
  | { kind: "device"; id: string; title: string; device: PairedDevice }
  | { kind: "activity"; id: string; title: string; entry: Activity };

export function capitalize(text: string): string {
  const [first, ...rest] = [...text];

  return first ? `${first.toUpperCase()}${rest.join("")}` : "";
}

export const deviceId = (device: PairedDevice) => `device:${device.name}:${device.paired}`;

export const activityId = (entry: Activity, index: number) =>
  `log:${entry.time_utc}:${entry.event}:${entry.device ?? ""}:${index}`;

export function itemsOf(state: SafetyLoad): SafetyItem[] {
  switch (state.kind) {
    case "Loading":
    case "Failed": {
      return [];
    }
    case "Loaded": {
      const devices = state.data.devices.map((device) => ({
        kind: "device" as const,
        id: deviceId(device),
        title: device.name,
        device,
      }));
      const entries = (state.data.log?.entries ?? []).map((entry, index) => ({
        kind: "activity" as const,
        id: activityId(entry, index),
        title: capitalize(entry.event),
        entry,
      }));

      return [...devices, ...entries];
    }
  }
}

export const logSpaceText = (log: ActivityLog | null) =>
  log ? `${log.percent}% of 32 MiB used` : "Unavailable";

export function detailTitle(state: SafetyLoad, item?: SafetyItem): string {
  if (item) {
    return item.title;
  }

  switch (state.kind) {
    case "Loading": {
      return "Safety";
    }
    case "Failed": {
      return "Safety data unavailable";
    }
    case "Loaded": {
      return "Safety overview";
    }
  }
}
