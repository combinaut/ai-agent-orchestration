import type { PairedDevice } from "#app/types/PairedDevice.ts";
import type { Safety } from "#app/types/Safety.ts";

export const phone: PairedDevice = {
  name: "Work iPhone",
  paired: "2026-12-01",
  current: true,
};

export const tablet: PairedDevice = {
  name: "Studio iPad",
  paired: "2026-12-10",
  current: false,
};

export const empty: Safety = {
  captured_utc: 1_767_180_000,
  stay: "30 days",
  devices: [],
  log: { percent: 0, full: false, entries: [] },
};

export const full: Safety = {
  captured_utc: 1_767_180_000,
  stay: "12 hours",
  devices: [phone, tablet],
  log: {
    percent: 14,
    full: false,
    entries: [
      { event: "signed in", device: "Work iPhone", time_utc: 1_767_179_900 },
      { event: "locked out", device: "A removed device", time_utc: 1_767_179_600 },
      { event: "started", device: null, time_utc: 1_767_179_000 },
    ],
  },
};

export const fullLog: Safety = {
  ...full,
  log: { percent: 100, full: true, entries: full.log?.entries ?? [] },
};

export const unreadableLog: Safety = {
  ...full,
  log: null,
};
