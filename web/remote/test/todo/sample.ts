import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";

const common = { age: null, reminder_due: false, text_on_mac: false };

export const merge: TodoItem = {
  ...common,
  id: "w-1",
  owner: "Harbor",
  title: "Keep the theme a user picked",
  age: "12 min",
  kind: {
    kind: "Merge",
    data: { pr_url: "https://github.com/example/shop/pull/214", pr_label: "example/shop#214" },
  },
  answer: {
    version: "v2",
    why: "Fixes the theme choice resetting after restart.",
    choices: ["Yes", "Not now"],
    pick: 1,
    link: "https://github.com/example/shop/pull/214",
  },
};

export const question: TodoItem = {
  id: "w-2",
  owner: "Lantern",
  title: "Should the date picker open on today or on the first free day?",
  age: "5 min",
  text_on_mac: false,
  reminder_due: true,
  kind: {
    kind: "Question",
    data: { choices: ["First free day", "Today"], in_pane: false, queued: false },
  },
  answer: {
    version: "v1",
    why: "Most trips start later in the week, so the first free day saves a tap.",
    choices: ["First free day", "Today"],
    pick: 1,
  },
};

export const stuck: TodoItem = {
  ...common,
  id: "s-3",
  owner: "Meadow",
  title: "dock-tests",
  age: "22 min",
  kind: { kind: "Stuck", data: { reason: { kind: "Waiting" }, minutes: 22 } },
};

export const deferred: TodoItem = {
  ...common,
  id: "w-4",
  owner: "Meadow",
  title: "Which old export format can go?",
  kind: {
    kind: "Question",
    data: { choices: ["CSV", "XML"], in_pane: false, queued: false },
  },
  answer: {
    version: "v4",
    why: "Only one legacy script reads XML.",
    choices: ["CSV", "XML"],
    pick: 2,
    not_before: "2027-01-04",
  },
};

export const empty: TodoSnapshot = {
  rev: 1,
  captured_utc: 0,
  status: { kind: "Live" },
  failures: [],
  merges: [],
  questions: [],
  stuck: [],
  later: [],
  snoozed: 0,
  omitted: 0,
};

export const full: TodoSnapshot = {
  ...empty,
  merges: [merge],
  questions: [question],
  stuck: [stuck],
  later: [deferred],
  snoozed: 0,
};
