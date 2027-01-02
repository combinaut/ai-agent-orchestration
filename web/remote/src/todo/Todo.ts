import { isStale, laterOf } from "#app/todo/words.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { computed, reactive, shallowRef, type Ref, type ShallowRef } from "vue";

const DRAFT_CLEARED = "Question changed or closed. Draft cleared.";
const MAX_FLIGHT = 4;
const MAX_TEXT = 512;

type Phase =
  | { state: "idle" }
  | { state: "pending"; spec: Spec }
  | { state: "failed"; spec: Spec; error: FailureInfo }
  | { state: "accepted" };

interface Entry {
  version: string;
  draft: string;
  writing: boolean;
  phase: Phase;
}

export interface FailureInfo {
  message: string;
  canRetry: boolean;
}

interface Spec {
  id: string;
  owner: string;
  v: string;
  kind: "answer" | "wake";
  path: string;
  body: Record<string, unknown>;
  choice?: number;
}

interface TodoHooks {
  data: ShallowRef<TodoSnapshot | undefined> | Ref<TodoSnapshot | undefined>;
  paused: () => boolean;
  post: (path: string, body: unknown) => Promise<Response>;
  refresh: () => void;
  retryDelayMs?: () => number;
}

interface Store {
  notice: string;
  laterOpen: boolean;
  entries: Map<string, Entry>;
  replacing: boolean;
}

interface Ctx {
  flights: Set<string>;
  replaceT?: ReturnType<typeof setTimeout>;

  h: TodoHooks;
  s: Store;
  held: ShallowRef<TodoSnapshot | undefined>;
  holdT?: ReturnType<typeof setTimeout>;
  noteT?: ReturnType<typeof setTimeout>;
  gen: number;
}

const LOST: FailureInfo = {
  message: "Could not reach your Mac. Your answer was not confirmed.",
  canRetry: true,
};

export const makeRequestId = (): string =>
  Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("");

function entryFor(c: Ctx, item: TodoItem) {
  const version = item.answer?.version;
  const entry = c.s.entries.get(item.id);
  return entry?.version === version ? entry : undefined;
}

function edit(c: Ctx, item: TodoItem) {
  const version = item.answer?.version;
  if (!version || !current(c, item.id, version)) {
    return;
  }
  if (!entryFor(c, item)) {
    c.s.entries.set(item.id, { version, draft: "", writing: false, phase: { state: "idle" } });
  }
  return c.s.entries.get(item.id);
}

function protectReplacement(c: Ctx) {
  c.s.replacing = true;
  clearTimeout(c.replaceT);
  c.replaceT = setTimeout(() => {
    c.s.replacing = false;
  }, 600);
}

async function readMsg(res: Response): Promise<string> {
  try {
    const raw = await res.text();
    const msg = raw ? (JSON.parse(raw) as { message?: unknown }).message : "";
    return typeof msg === "string" ? msg.trim() : "";
  } catch {
    return "";
  }
}

const ERR: Record<number, [string, boolean]> = {
  409: ["This question changed. Open it again.", false],
  429: ["Too many replies just now. Try again in a moment.", true],
  503: ["Your Mac is busy. Try again in a moment.", true],
  401: ["Sign in again to answer.", false],
  403: ["Sign in again to answer.", false],
  410: ["Sign in again to answer.", false],
};

function httpErr(status: number, msg: string): FailureInfo {
  const [base, canRetry] = ERR[status] ?? ["Check your answer and try again.", false];

  return { message: msg || base, canRetry };
}

const allItems = (snap: TodoSnapshot) => [
  ...(snap.questions ?? []),
  ...(snap.merges ?? []),
  ...laterOf(snap),
];

function current(c: Ctx, id: string, version: string) {
  const snap = c.h.data.value;
  return snap && allItems(snap).some((i) => i.id === id && i.answer?.version === version);
}

function online(c: Ctx) {
  const snap = c.h.data.value;
  return snap && !c.h.paused() && !isStale(snap);
}

function specFor(item: TodoItem, v: string, extra: Record<string, unknown>): Spec {
  return {
    id: item.id,
    owner: item.owner,
    v,
    kind: "answer",
    path: "/api/todo/answer",
    body: { id: item.id, version: v, ...extra },
    choice: typeof extra.choice === "number" ? extra.choice : undefined,
  };
}

function say(c: Ctx, text: string) {
  c.s.notice = text;
  clearTimeout(c.noteT);
  c.noteT = setTimeout(() => {
    c.s.notice = "";
  }, 4_000);
}

function endHold(c: Ctx) {
  clearTimeout(c.holdT);
  c.holdT = undefined;
  c.held.value = undefined;
}

function canWrite(c: Ctx, item: TodoItem) {
  return (
    online(c) &&
    !c.s.replacing &&
    !c.flights.has(item.id) &&
    c.flights.size < MAX_FLIGHT &&
    entryFor(c, item)?.phase.state !== "accepted"
  );
}

async function retryLost(c: Ctx, spec: Spec, g: number): Promise<Response | undefined> {
  const ms = c.h.retryDelayMs?.() ?? 200 + Math.floor(Math.random() * 250);
  if (ms > 0) {
    await new Promise((r) => setTimeout(r, ms));
  }

  if (g !== c.gen || !online(c) || !current(c, spec.id, spec.v)) {
    return;
  }
  return c.h.post(spec.path, spec.body).catch(() => undefined);
}

function finish(
  c: Ctx,
  entry: Entry,
  { spec, res, message }: { spec: Spec; res?: Response; message: string },
) {
  if (res?.ok) {
    entry.phase = { state: "accepted" };
    entry.draft = "";
    say(c, spec.kind === "wake" ? "Brought back" : `Sent to ${spec.owner}`);
    return;
  }
  entry.phase = { state: "failed", spec, error: res ? httpErr(res.status, message) : LOST };
  if (res?.status === 409) {
    c.h.refresh();
  }
}

async function runSend(c: Ctx, item: TodoItem, spec: Spec) {
  const entry = edit(c, item);
  if (!entry) {
    return;
  }
  const g = c.gen;
  c.flights.add(item.id);
  entry.phase = { state: "pending", spec };
  try {
    const res = await c.h.post(spec.path, spec.body).catch(() => retryLost(c, spec, g));
    const message = res && !res.ok ? await readMsg(res) : "";
    if (g !== c.gen) {
      return;
    }
    finish(c, entry, { spec, res, message });
  } finally {
    if (g === c.gen) {
      c.flights.delete(item.id);
    }
  }
}

function answer(c: Ctx, item: TodoItem, value: string | number) {
  if (!item.answer) {
    return;
  }
  const phase = entryFor(c, item)?.phase;
  const field = typeof value === "string" ? "text" : "choice";
  if (phase?.state === "failed" && phase.error.canRetry && phase.spec.body[field] === value) {
    return runSend(c, item, phase.spec);
  }
  return runSend(
    c,
    item,
    specFor(item, item.answer.version, { request_id: makeRequestId(), [field]: value }),
  );
}

async function submitChoice(c: Ctx, item: TodoItem, choice: number) {
  const a = item.answer;

  if (
    a &&
    Number.isInteger(choice) &&
    choice >= 1 &&
    choice <= a.choices.length &&
    canWrite(c, item)
  ) {
    await answer(c, item, choice);
  }
}

const validText = (text: string) => text && [...text].length <= MAX_TEXT && !text.includes("\0");

async function submitText(c: Ctx, item: TodoItem, raw: string) {
  const v = item.answer?.version;
  if (!v || !canWrite(c, item)) {
    return;
  }

  const entry = edit(c, item);
  if (!entry) {
    return;
  }
  entry.draft = raw;
  const text = raw.trim();
  if (!validText(text)) {
    const message = text
      ? "Keep your answer within 512 characters."
      : "Write an answer before sending.";
    entry.phase = {
      state: "failed",
      spec: specFor(item, v, {}),
      error: { message, canRetry: false },
    };
    return;
  }

  await answer(c, item, text);
}

async function submitWake(c: Ctx, item: TodoItem) {
  const v = item.answer?.version;

  if (v && canWrite(c, item)) {
    await runSend(c, item, {
      id: item.id,
      owner: item.owner,
      v,
      kind: "wake",
      path: "/api/todo/wake",
      body: { id: item.id, version: v },
    });
  }
}

function reconcileCtx(c: Ctx, snap: TodoSnapshot) {
  const vers = new Map(
    allItems(snap).flatMap((i) => (i.answer ? [[i.id, i.answer.version] as const] : [])),
  );
  for (const [id, entry] of c.s.entries) {
    if (vers.get(id) === entry.version) {
      continue;
    }
    if (entry.draft && entry.phase.state !== "accepted") {
      say(c, DRAFT_CLEARED);
    }
    c.s.entries.delete(id);
  }
}

function clearCtx(c: Ctx) {
  c.gen += 1;
  endHold(c);
  clearTimeout(c.noteT);
  c.s.notice = "";
  c.s.laterOpen = false;
  c.s.entries.clear();
  c.flights.clear();
  clearTimeout(c.replaceT);
  c.s.replacing = false;
}

function buildView(c: Ctx) {
  return computed<TodoSnapshot | undefined>(() => {
    const base = c.held.value ?? c.h.data.value;
    const keep = (item: TodoItem) => entryFor(c, item)?.phase.state !== "accepted";

    return (
      base && {
        ...base,
        questions: (base.questions ?? []).filter(keep),
        merges: (base.merges ?? []).filter(keep),
        later: base.later?.filter(keep),
      }
    );
  });
}

async function retryFailed(c: Ctx, item: TodoItem) {
  const entry = entryFor(c, item);
  const phase = entry?.phase;
  if (!entry || phase?.state !== "failed" || !phase.error.canRetry || !canWrite(c, item)) {
    return;
  }
  if (typeof phase.spec.body.text === "string") {
    await submitText(c, item, entry.draft);
  } else {
    await runSend(c, item, phase.spec);
  }
}

function editor(c: Ctx, item: TodoItem) {
  const entry = entryFor(c, item);
  return {
    draft: entry?.draft ?? "",
    writing: entry?.writing ?? false,
    toggle() {
      const e = edit(c, item);
      if (e) {
        e.writing = !e.writing;
      }
    },
    input(value: string) {
      const e = edit(c, item);
      if (e) {
        e.draft = value;
      }
    },
  };
}

function pending(c: Ctx, id: string) {
  const phase = c.s.entries.get(id)?.phase;
  return phase?.state === "pending" ? phase.spec : undefined;
}

function failure(c: Ctx, id: string) {
  const phase = c.s.entries.get(id)?.phase;
  return phase?.state === "failed"
    ? { ...phase.error, text: typeof phase.spec.body.text === "string" }
    : undefined;
}

function startHold(c: Ctx) {
  if (!c.held.value && c.h.data.value) {
    c.held.value = c.h.data.value;
    c.holdT = setTimeout(() => endHold(c), 2_000);
  }
}

/** Single state owner for To do submissions, wake actions, and optimistic reconciliation. */
function context(hooks: TodoHooks): Ctx {
  return {
    h: hooks,
    s: reactive({
      notice: "",
      laterOpen: false,
      entries: new Map<string, Entry>(),
      replacing: false,
    }),
    held: shallowRef<TodoSnapshot | undefined>(),
    gen: 0,
    flights: new Set(),
  };
}
export function createTodo(hooks: TodoHooks) {
  const c = context(hooks);
  return {
    notice: computed(() => c.s.notice),
    draftCleared: computed(() => c.s.notice === DRAFT_CLEARED),
    laterOpen: computed(() => c.s.laterOpen),
    view: buildView(c),
    replacing: computed(() => c.s.replacing),
    protectReplacement: () => protectReplacement(c),
    editor: (item: TodoItem) => editor(c, item),
    pendingOf: (id: string) => pending(c, id),
    errorOf: (id: string) => failure(c, id),

    toggleLater: () => {
      c.s.laterOpen = !c.s.laterOpen;
    },
    holdStart: () => startHold(c),
    holdEnd: () => endHold(c),
    reconcile: (snap: TodoSnapshot) => reconcileCtx(c, snap),
    clear: () => clearCtx(c),
    answerChoice: (item: TodoItem, choice: number) => submitChoice(c, item, choice),
    answerText: (item: TodoItem, raw: string) => submitText(c, item, raw),
    wake: (item: TodoItem) => submitWake(c, item),
    retry: (item: TodoItem) => retryFailed(c, item),
  };
}

export type Todo = ReturnType<typeof createTodo>;
