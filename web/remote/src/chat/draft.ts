import type { Item } from "#app/chat/upload.ts";
import type { ChatSent } from "#app/types/ChatSent.ts";
import { ref } from "vue";

export const KEY = "orch-messages";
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
function storedText(): string | null {
  try {
    return localStorage.getItem(KEY);
  } catch {
    return null;
  }
}

function store(text: string) {
  try {
    localStorage.setItem(KEY, text);

    return true;
  } catch {
    return false;
  }
}

const NOTHING = JSON.stringify({ drafts: {}, messages: [] });

/** Reads the drafts and the messages that this phone keeps. */
export function readKept(): Kept {
  try {
    const { drafts, messages } = JSON.parse(storedText() ?? "");
    const known = Object.entries(drafts as Kept["drafts"]).filter(([, draft]) => isDraft(draft));

    return { drafts: Object.fromEntries(known), messages: messages.filter(isMessage) };
  } catch {
    return { drafts: {}, messages: [] };
  }
}

/** Clears the storage, and tells this page what the browser tells only the other tabs. */
export function forgetKept() {
  try {
    localStorage.removeItem(KEY);
  } catch {
    // A closed storage holds nothing.
  }

  dispatchEvent(new StorageEvent("storage", { key: KEY }));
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

/** What this phone keeps. The storage is shared, so each change starts from what it holds. */
export class Shelf {
  readonly kept = ref<Kept>(readKept());
  /** The storage did not take the last change, so only this page has it. */
  readonly isFull = ref(false);
  /** The storage when this page last read or wrote it. */
  private stored: string | null | undefined = storedText();

  constructor(changed: () => void) {
    addEventListener("storage", ({ key, newValue }) => {
      if (key !== KEY && key !== null) {
        return;
      }

      if (newValue === null) {
        this.isFull.value = false;
        this.stored = undefined;
      }

      this.refresh();
      changed();
    });
  }

  /** Takes over what another tab has written, unless only this page has the newest words. */
  refresh() {
    const now = storedText();

    // The same words in a new object would draw the whole page again.
    if (now !== this.stored && !this.isFull.value) {
      this.kept.value = readKept();
      this.stored = now;
    }
  }

  change(work: (kept: Kept) => void) {
    this.refresh();
    work(this.kept.value);
    const text = JSON.stringify(this.kept.value);

    if (text === (this.stored ?? NOTHING)) {
      this.isFull.value = false;
    } else {
      this.isFull.value = !store(text);
      this.stored = storedText();
    }
  }
}
