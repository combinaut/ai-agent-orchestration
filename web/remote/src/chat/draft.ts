import type { Item } from "#app/chat/upload.ts";
import type { ChatSent } from "#app/types/ChatSent.ts";
import { ref } from "vue";

export const KEY = "orch-messages";
export const DRAFTS_KEY = "orch-drafts";
const HELD_KEY = "orch-held";
const LONGEST_HOLD_MS = 300_000;
export const LIMITS = { drafts: 16, messages: 16, bytes: 4_096 };

export interface Draft {
  files?: Item[];
  id: string;
  text: string;
}

export interface Message {
  files?: Item[];
  id: string;
  /** The seat of the agent, which a successor takes over. */
  seat: string;
  text: string;
  /** The last item of the conversation when the message was written. */
  after?: string;
  /** "not_sent" says that the Mac does not have it, "unknown" that the Mac may have forgotten it. */
  state: "sending" | "sent" | "read" | "not_sent" | "unknown";
  waits: ChatSent["waits"];
  why: ChatSent["why"];
  /** The button Send again starts a new round of wakes. */
  again: boolean;
  /** When it went out without a clear answer. 0 while the Mac cannot have it. */
  at: number;
  /** It does not go out before this time. */
  next: number;
  tries: number;
}

/** A message that the Mac cannot have. */
export const FRESH = {
  state: "sending",
  waits: null,
  why: null,
  again: false,
  at: 0,
  next: 0,
  tries: 0,
} as const;

export interface Kept {
  drafts: Record<string, Draft>;
  messages: Message[];
}

function validFiles(files: unknown) {
  return (
    files === undefined ||
    (Array.isArray(files) &&
      files.length <= 4 &&
      files.every(
        (file) =>
          typeof file?.name === "string" &&
          typeof file.id === "string" &&
          typeof file.size === "number" &&
          typeof file.ready === "boolean",
      ))
  );
}

const isDraft = (draft: Partial<Draft> | null) =>
  typeof draft?.id === "string" && typeof draft.text === "string" && validFiles(draft.files);

const TYPES = {
  id: "string",
  seat: "string",
  text: "string",
  at: "number",
  next: "number",
  tries: "number",
};
const STATES = new Set(["sending", "sent", "read", "not_sent", "unknown"]);

const isMessage = (message: Record<string, unknown> | null) =>
  Object.entries(TYPES).every(([key, type]) => typeof message?.[key] === type) &&
  STATES.has(String(message?.["state"])) &&
  validFiles(message?.["files"]);

/** A closed storage holds nothing. */
function storedText(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key: string, text: string) {
  try {
    localStorage.setItem(key, text);

    return true;
  } catch {
    return false;
  }
}

type Entries<T> = Map<string, T>;

interface Format<T> {
  key: string;
  parse: (text: string) => Entries<T>;
  print: (entries: Entries<T>) => string;
  /** The words of this page win over a change of another tab. */
  isMineFirst: boolean;
}

const DRAFTS: Format<Draft> = {
  key: DRAFTS_KEY,
  parse: (text) =>
    new Map(Object.entries(JSON.parse(text) as Kept["drafts"]).filter(([, one]) => isDraft(one))),
  print: (drafts) => JSON.stringify(Object.fromEntries(drafts)),
  isMineFirst: true,
};

const MESSAGES: Format<Message> = {
  key: KEY,
  parse: (text) => byId(JSON.parse(text).messages.filter(isMessage)),
  print: (messages) => JSON.stringify({ messages: [...messages.values()] }),
  isMineFirst: false,
};

const byId = (messages: Message[]) => new Map(messages.map((one) => [one.id, one]));

function parsed<T>({ parse }: Format<T>, text: string | null): Entries<T> {
  try {
    return parse(text ?? "");
  } catch {
    return new Map();
  }
}

/** Reads the drafts and the messages that this phone keeps. */
export function readKept(): Kept {
  return {
    drafts: Object.fromEntries(parsed(DRAFTS, storedText(DRAFTS_KEY))),
    messages: [...parsed(MESSAGES, storedText(KEY)).values()],
  };
}

/** Clears the storage and the unstored words of every tab. */
export function forgetKept() {
  for (const key of [KEY, DRAFTS_KEY, HELD_KEY]) {
    try {
      localStorage.removeItem(key);
    } catch {
      // A closed storage holds nothing.
    }
  }

  dispatchEvent(new StorageEvent("storage", { key: KEY }));
  // The browser reports only a key that was there.
  const channel = new BroadcastChannel(KEY);
  // oxlint-disable-next-line unicorn/require-post-message-target-origin
  channel.postMessage(null);
  channel.close();
}

/** Only what the storage did not take. */
let heldUntil = 0;

/** The Mac takes no question from any tab for this time. */
export function holdQuestions(ms: number) {
  const until = Date.now() + ms;
  heldUntil = store(HELD_KEY, String(until)) ? 0 : until;
}

/** How long the Mac still takes no question. A time too far away comes from another clock. */
export function questionsHeldFor() {
  const left = [heldUntil, Number(storedText(HELD_KEY))].map((until) => until - Date.now());

  return Math.max(0, ...left.filter((ms) => ms <= LONGEST_HOLD_MS));
}

/** Runs the work while no other tab runs its own. A browser without locks runs it at once. */
export async function alone<T>(work: () => T): Promise<T> {
  const { locks } = navigator as Partial<Navigator>;

  return locks ? locks.request(KEY, work) : work();
}

/** Runs the work when no other tab has this seat, and keeps the seat until `signal` ends it. */
export async function own(seat: string, signal: AbortSignal, work: () => void) {
  const { locks } = navigator as Partial<Navigator>;

  if (!locks) {
    work();
    return;
  }

  const hold = () =>
    new Promise<void>((done) => {
      signal.addEventListener("abort", () => done());
      work();
    });
  await locks.request(`${KEY}-${seat}`, { signal }, hold).catch(() => {
    if (!signal.aborted) {
      work();
    }
  });
}

interface Unstored<T> {
  /** What the storage had in its place. */
  was: string | undefined;
  /** None when this page has removed it. */
  now: T | undefined;
}

/** One key of the storage. What the storage has belongs to all tabs, and the page owns only the rest. */
class Part<T> {
  private readonly format: Format<T>;
  private readonly unstored = new Map<string, Unstored<T>>();
  /** The storage when this page last read or wrote it. */
  private text: string | null | undefined;
  private stored = new Map<string, string>();

  constructor(format: Format<T>) {
    this.format = format;
  }

  get isFull() {
    return this.unstored.size > 0;
  }

  isOnlyHere(id: string) {
    return this.unstored.has(id) && !this.stored.has(id);
  }

  /** Returns what the page shows now. None without news. */
  read(): Entries<T> | undefined {
    const text = storedText(this.format.key);

    if (text === this.text) {
      return undefined;
    }

    const entries = parsed(this.format, text);
    this.take(text, entries);

    for (const [id, { was, now }] of this.unstored) {
      if (!this.format.isMineFirst && this.stored.get(id) !== was) {
        this.unstored.delete(id);
      } else if (now === undefined) {
        entries.delete(id);
      } else {
        entries.set(id, now);
      }
    }

    return entries;
  }

  write(entries: Entries<T>) {
    const text = this.format.print(entries);
    const isSame = text === (this.text ?? this.format.print(new Map()));
    this.unstored.clear();

    if (isSame) {
      return;
    }

    if (store(this.format.key, text)) {
      this.take(text, entries);
      return;
    }

    for (const id of new Set([...this.stored.keys(), ...entries.keys()])) {
      const now = entries.get(id);
      const was = this.stored.get(id);

      if (was !== (now && JSON.stringify(now))) {
        this.unstored.set(id, { was, now });
      }
    }
  }

  forget() {
    this.unstored.clear();
    this.text = undefined;
  }

  private take(text: string | null, entries: Entries<T>) {
    this.text = text;
    this.stored = new Map([...entries].map(([id, one]) => [id, JSON.stringify(one)]));
  }
}

/** What this phone keeps. The storage is shared, so each change starts from what it holds. */
export class Shelf {
  readonly kept = ref<Kept>({ drafts: {}, messages: [] });
  /** The storage did not take a change, so only this page has it. */
  readonly isFull = ref(false);
  private readonly drafts = new Part(DRAFTS);
  private readonly messages = new Part(MESSAGES);

  constructor(changed: () => void, forgotten: () => void) {
    const forget = () => {
      forgotten();
      this.drafts.forget();
      this.messages.forget();
      this.refresh();
      changed();
    };

    this.refresh();
    new BroadcastChannel(KEY).addEventListener("message", forget);
    addEventListener("storage", ({ key, newValue }) => {
      if (key === null || (key === KEY && newValue === null)) {
        forget();
      } else if (key === KEY || key === DRAFTS_KEY) {
        this.refresh();
        changed();
      }
    });
  }

  /** No other tab can know this message. */
  isOnlyHere(id: string) {
    return this.messages.isOnlyHere(id);
  }

  /** Takes over what another tab has written. */
  refresh() {
    const drafts = this.drafts.read();
    const messages = this.messages.read();

    // The same words in a new object would draw the whole page again.
    if (drafts) {
      this.kept.value.drafts = Object.fromEntries(drafts);
    }

    if (messages) {
      this.kept.value.messages = [...messages.values()];
    }

    this.tellFull();
  }

  change(work: (kept: Kept) => void) {
    this.refresh();
    work(this.kept.value);
    const { drafts, messages } = this.kept.value;
    this.messages.write(byId(messages));
    this.drafts.write(new Map(Object.entries(drafts)));
    this.tellFull();
  }

  private tellFull() {
    this.isFull.value = this.drafts.isFull || this.messages.isFull;
  }
}
