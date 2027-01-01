import type { ChatItem } from "#app/types/ChatItem.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";

/** What the phone keeps of one conversation. An earlier page may go over it by its own size. */
export const LIMITS = { items: 256, letters: 256 * 1024 };

export interface Talk {
  generation: string;
  items: ChatItem[];
  before: string | null;
  /** Newer steps, or a whole new session, wait until the reader goes to now. */
  behind?: "steps" | "session";
}

const fresh = ({ generation, items, before }: ChatPage): Talk => ({ generation, items, before });

const isOver = (items: ChatItem[]) =>
  items.length > LIMITS.items ||
  items.reduce((sum, { text }) => sum + text.length, 0) > LIMITS.letters;

/** Takes the newest window. What a reader looks at stays. */
export function withLatest(talk: Talk | undefined, page: ChatPage, isReading: boolean): Talk {
  if (!talk) {
    return fresh(page);
  }

  // The Mac sends an empty page until it has read the log.
  if (page.items.length === 0) {
    return talk;
  }

  if (talk.generation !== page.generation) {
    return isReading ? { ...talk, before: null, behind: "session" } : fresh(page);
  }

  if (talk.behind) {
    return isReading ? { ...talk, items: updated(talk.items, page.items) } : fresh(page);
  }

  return joined(talk, page, isReading);
}

function joined(talk: Talk, page: ChatPage, isReading: boolean): Talk {
  const isInPage = idsOf(page.items);
  const start = talk.items.findIndex(({ id }) => isInPage.has(id));
  const older = talk.items.slice(0, Math.max(0, start)).filter(({ id }) => !isInPage.has(id));
  const items = [...older, ...page.items];

  if (start === -1 || isOver(items)) {
    return isReading
      ? { ...talk, items: updated(talk.items, page.items), behind: "steps" }
      : fresh(page);
  }

  return { ...talk, items, before: older.length === 0 ? page.before : talk.before };
}

/** Puts older items first. Newer ones leave when the memory is full. */
export function withEarlier(talk: Talk, page: ChatPage): Talk {
  const known = idsOf(talk.items);
  const older = page.items.filter(({ id }) => !known.has(id));
  const items = [...older, ...talk.items];
  const least = older.length + 1;
  let isCut = false;

  while (items.length > least && isOver(items)) {
    items.pop();
    isCut = true;
  }

  const behind = talk.behind ?? (isCut ? "steps" : undefined);

  return { ...talk, items, before: page.before, ...(behind && { behind }) };
}

const idsOf = (items: ChatItem[]) => new Set(items.map(({ id }) => id));

function updated(items: ChatItem[], newer: ChatItem[]) {
  const byId = new Map(newer.map((item) => [item.id, item]));

  return items.map((item) => byId.get(item.id) ?? item);
}
