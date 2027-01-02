import { isStale, laterOf } from "#app/todo/words.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { computed, reactive, shallowRef, type Ref, type ShallowRef } from "vue";

const MAX_ITEMS = 64;
const MAX_FLIGHT = 4;
const MAX_TEXT = 512;

export interface PendingAction {
  kind: "answer" | "wake";
  version: string;
  choice?: number;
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
  pending: Record<string, PendingAction>;
  failed: Record<string, FailureInfo & { spec: Spec }>;
  done: Record<string, string>;
}

interface Ctx {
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

function put<V>(map: Record<string, V>, key: string, val: V) {
  map[key] = val;
  const keys = Object.keys(map);

  if (keys.length > MAX_ITEMS && keys[0] !== undefined) {
    delete map[keys[0]];
  }
}

function prune<V>(map: Record<string, V>, ok: (k: string, v: V) => boolean) {
  for (const [k, v] of Object.entries(map)) {
    if (!ok(k, v)) {
      delete map[k];
    }
  }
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

const openOnly = (done: Record<string, string>) => (i: TodoItem) =>
  !i.answer || done[i.id] !== i.answer.version;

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

function canWrite(c: Ctx, id: string, v: string): boolean {
  const snap = c.h.data.value;

  return (
    Boolean(snap) &&
    !c.h.paused() &&
    !isStale(snap as TodoSnapshot) &&
    !c.s.pending[id] &&
    Object.keys(c.s.pending).length < MAX_FLIGHT &&
    c.s.done[id] !== v
  );
}

async function retryLost(c: Ctx, spec: Spec, g: number): Promise<Response | "gone" | undefined> {
  const ms = c.h.retryDelayMs?.() ?? 200 + Math.floor(Math.random() * 250);
  if (ms > 0) {
    await new Promise((r) => setTimeout(r, ms));
  }

  const snap = c.h.data.value;
  if (g !== c.gen || !snap) {
    return undefined;
  }

  const present = allItems(snap).some((i) => i.id === spec.id && i.answer?.version === spec.v);
  return present ? c.h.post(spec.path, spec.body).catch(() => undefined) : "gone";
}

async function failHttp(c: Ctx, spec: Spec, res: Response) {
  const g = c.gen;
  const msg = await readMsg(res);

  if (g !== c.gen) {
    return;
  }

  if (res.status === 409) {
    c.h.refresh();
  }
  put(c.s.failed, spec.id, { spec, ...httpErr(res.status, msg) });
}

async function finish(c: Ctx, spec: Spec, res: Response | "gone" | undefined) {
  if (res === "gone" || res?.ok) {
    if (res !== "gone") {
      put(c.s.done, spec.id, spec.v);
    }
    say(c, spec.kind === "wake" ? "Brought back" : `Sent to ${spec.owner}`);
  } else if (!res) {
    put(c.s.failed, spec.id, { spec, ...LOST });
  } else {
    await failHttp(c, spec, res);
  }
}

async function runSend(c: Ctx, spec: Spec) {
  const g = c.gen;
  c.s.pending[spec.id] = { kind: spec.kind, version: spec.v, choice: spec.choice };
  delete c.s.failed[spec.id];

  try {
    let res: Response | "gone" | undefined;
    try {
      res = await c.h.post(spec.path, spec.body);
    } catch {
      res = await retryLost(c, spec, g);
    }
    if (g === c.gen) {
      await finish(c, spec, res);
    }
  } finally {
    if (g === c.gen) {
      delete c.s.pending[spec.id];
    }
  }
}

async function submitChoice(c: Ctx, item: TodoItem, choice: number) {
  const a = item.answer;

  if (
    a &&
    Number.isInteger(choice) &&
    choice >= 1 &&
    choice <= a.choices.length &&
    canWrite(c, item.id, a.version)
  ) {
    await runSend(c, specFor(item, a.version, { request_id: makeRequestId(), choice }));
  }
}

async function submitText(c: Ctx, item: TodoItem, raw: string) {
  const v = item.answer?.version;
  if (!v || !canWrite(c, item.id, v)) {
    return;
  }

  const text = raw.trim();
  if (!text || [...text].length > MAX_TEXT || text.includes("\0")) {
    const message = text
      ? "Keep your answer within 512 characters."
      : "Write an answer before sending.";
    put(c.s.failed, item.id, { spec: specFor(item, v, {}), message, canRetry: false });
    return;
  }

  await runSend(c, specFor(item, v, { request_id: makeRequestId(), text }));
}

async function submitWake(c: Ctx, item: TodoItem) {
  const v = item.answer?.version;

  if (v && canWrite(c, item.id, v)) {
    await runSend(c, {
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
  prune(c.s.done, (id, v) => vers.get(id) === v);
  prune(c.s.failed, (id, e) => vers.get(id) === e.spec.v);
}

function clearCtx(c: Ctx) {
  c.gen += 1;
  endHold(c);
  clearTimeout(c.noteT);
  c.s.notice = "";
  c.s.laterOpen = false;
  c.s.pending = {};
  c.s.failed = {};
  c.s.done = {};
}

function buildView(c: Ctx) {
  return computed<TodoSnapshot | undefined>(() => {
    const base = c.held.value ?? c.h.data.value;
    const keep = openOnly(c.s.done);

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
  const e = c.s.failed[item.id];

  if (e?.canRetry && item.answer?.version === e.spec.v && canWrite(c, item.id, e.spec.v)) {
    await runSend(c, e.spec);
  }
}

function startHold(c: Ctx) {
  if (!c.held.value && c.h.data.value) {
    c.held.value = c.h.data.value;
    c.holdT = setTimeout(() => endHold(c), 2_000);
  }
}

/** Single state owner for To do submissions, wake actions, and optimistic reconciliation. */
export function createTodo(hooks: TodoHooks) {
  const c: Ctx = {
    h: hooks,
    s: reactive({ notice: "", laterOpen: false, pending: {}, failed: {}, done: {} }),
    held: shallowRef<TodoSnapshot | undefined>(),
    gen: 0,
  };

  return {
    notice: computed(() => c.s.notice),
    laterOpen: computed(() => c.s.laterOpen),
    view: buildView(c),
    pendingOf: (id: string) => c.s.pending[id],
    errorOf: (id: string): FailureInfo | undefined => c.s.failed[id],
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
