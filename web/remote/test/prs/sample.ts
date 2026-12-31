import type { PrItem } from "#app/types/PrItem.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";

export const failing: PrItem = {
  id: "pr-214",
  repo: "example/shop",
  number: 214,
  url: "https://github.com/example/shop/pull/214",
  title: "Keep the theme when the tab changes",
  owner: "Harbor",
  base: "main",
  head_short: "a1b2c3d4",
  state: { kind: "ChecksFailing" },
  failures: ["lint", "unit-tests"],
  gate: { review: true, defense: true },
};

export const threads: PrItem = {
  id: "pr-215",
  repo: "example/shop",
  number: 215,
  url: "https://github.com/example/shop/pull/215",
  title: "Refine date picker focus ring",
  owner: "Meadow",
  base: "main",
  head_short: "deadbeef",
  state: { kind: "UnresolvedThreads" },
  failures: [],
  gate: { review: true, defense: false },
};

export const approved: PrItem = {
  id: "pr-216",
  repo: "example/shop",
  number: 216,
  url: "https://github.com/example/shop/pull/216",
  title: "Trim stale cache entries on start",
  owner: "",
  base: "release",
  head_short: "12345678",
  state: { kind: "Approved" },
  failures: [],
  gate: { review: true, defense: true },
};

export const empty: PrsSnapshot = {
  rev: 1,
  captured_utc: 1_767_180_000,
  status: { kind: "Live" },
  failures: [],
  items: [],
  omitted: 0,
  unreadable: 0,
};

export const full: PrsSnapshot = {
  ...empty,
  items: [failing, threads, approved],
};
