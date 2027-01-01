import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";

const common = { age: null, reminder_due: false, text_on_mac: false };

export const merge: TodoItem = {
  ...common,
  id: "w-1",
  owner: "Harbor",
  title: "Keep the theme a user picked",
  kind: {
    kind: "Merge",
    data: { pr_url: "https://github.com/example/shop/pull/214", pr_label: "example/shop#214" },
  },
};

export const question: TodoItem = {
  id: "w-2",
  owner: "Lantern",
  title: "Should the date picker open on today or on the first free day?",
  age: "5m",
  text_on_mac: false,
  reminder_due: true,
  kind: {
    kind: "Question",
    data: { choices: ["First free day", "Today"], in_pane: false, queued: true },
  },
};

export const stuck: TodoItem = {
  ...common,
  id: "s-3",
  owner: "Meadow",
  title: "dock-tests",
  kind: { kind: "Stuck", data: { reason: { kind: "Waiting" }, minutes: 22 } },
};

export const empty: TodoSnapshot = {
  rev: 1,
  captured_utc: 0,
  status: { kind: "Live" },
  failures: [],
  merges: [],
  questions: [],
  stuck: [],
  snoozed: 0,
  omitted: 0,
};

export const full: TodoSnapshot = {
  ...empty,
  merges: [merge],
  questions: [question],
  stuck: [stuck],
  snoozed: 1,
};
