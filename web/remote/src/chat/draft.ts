import type { ChatSent } from "#app/types/ChatSent.ts";

export const KEY = "orch-messages";
export const LIMITS = { drafts: 16, messages: 16, bytes: 4_096 };

export interface Message {
  id: string;
  /** The seat of the agent, which a successor takes over. */
  seat: string;
  text: string;
  /** The last item of the conversation when the message was written. */
  after?: string;
  state: "sending" | "sent" | "read" | "not_sent";
  waits: ChatSent["waits"];
  why: ChatSent["why"];
  /** The button Send again starts a new round of wakes. */
  again: boolean;
  /** No answer came, so the Mac may hold the message. */
  isUnsure: boolean;
}

export interface Kept {
  drafts: Record<string, string>;
  messages: Message[];
}

const isMessage = (message: Partial<Message> | null) =>
  [message?.id, message?.seat, message?.text].every((part) => typeof part === "string") &&
  ["sending", "sent", "read", "not_sent"].includes(message?.state ?? "");

/** The storage as it is. None stands for a closed storage. */
export function storedText(): string | null | undefined {
  try {
    return localStorage.getItem(KEY);
  } catch {
    return undefined;
  }
}

/** Reads the drafts and the messages that this phone keeps. */
export function readKept(): Kept {
  try {
    const { drafts, messages } = JSON.parse(localStorage.getItem(KEY) ?? "");
    const texts = Object.entries(drafts).filter(([, text]) => typeof text === "string");

    return {
      drafts: Object.fromEntries(texts) as Kept["drafts"],
      messages: messages.filter(isMessage),
    };
  } catch {
    return { drafts: {}, messages: [] };
  }
}

/** A full or closed storage keeps nothing over a reload. Returns what it holds now. */
export function keep(kept: Kept): string | undefined {
  try {
    const text = JSON.stringify(kept);
    localStorage.setItem(KEY, text);

    return text;
  } catch {
    return undefined;
  }
}

export function forgetKept() {
  try {
    localStorage.removeItem(KEY);
  } catch {
    // A closed storage holds nothing.
  }
}
