import type { ChatItem } from "#app/types/ChatItem.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";

/** What the phone keeps of one conversation. An earlier page may go over it by its own size. */
export const LIMITS = { items: 1_024, letters: 1_024 * 1_024 };
/** The room that one earlier page needs. */
const EARLIER = { items: 512, letters: 128 * 1_024 };

export type Window = Omit<ChatPage, "status">;

export interface Talk {
  generation: string;
  items: ChatItem[];
  before: string | null;
  /** The cursor before each item that began a page. */
  starts: ReadonlyMap<string, string | null>;
  /** Newer steps, or a whole new session, wait until the reader goes to now. */
  behind?: "steps" | "session";
}

const fresh = ({ generation, items, before }: Window): Talk => ({
  generation,
  items,
  before,
  starts: new Map(items.slice(0, 1).map(({ id }) => [id, before])),
});

/** How many of the items fit, counted from the first. */
function fitting(items: readonly ChatItem[]) {
  let letters = 0;
  const end = items.findIndex(({ text }, at) => {
    letters += text.length;

    return at >= LIMITS.items || letters > LIMITS.letters;
  });

  return end === -1 ? items.length : end;
}

/** One more earlier page fits above this item, or above all of them. */
export function hasRoom({ items }: Talk, near?: string): boolean {
  const kept = items.slice(0, endAt(items, near));
  const letters = kept.reduce((sum, { text }) => sum + text.length, 0);

  return kept.length + EARLIER.items <= LIMITS.items && letters + EARLIER.letters <= LIMITS.letters;
}

/** The place behind this item, or behind all of them. */
const endAt = (items: readonly ChatItem[], id?: string) =>
  items.findIndex((item) => item.id === id) + 1 || items.length;

/** A page with the cursor it was asked for leads nowhere. */
export const isNext = (talk: Talk, page: Window) =>
  talk.generation === page.generation && talk.before !== page.before;

/** The newest window of the same log goes on somewhere behind the kept words. */
export function isApart({ generation, items, behind }: Talk, page: Window): boolean {
  const isInPage = idsOf(page.items);

  return (
    !behind &&
    generation === page.generation &&
    items.length > 0 &&
    !items.some(({ id }) => isInPage.has(id))
  );
}

/** Takes the newest window. What a reader looks at stays. Without news the talk stays the same. */
export function withLatest(talk: Talk | undefined, page: Window, isReading: boolean): Talk {
  const next = latest(talk, page, isReading);

  return talk && isSame(next, talk) ? talk : next;
}

function latest(talk: Talk | undefined, page: Window, isReading: boolean): Talk {
  if (!talk) {
    return fresh(page);
  }

  // The Mac sends an empty page until it has read the log.
  if (page.items.length === 0) {
    return talk;
  }

  if (talk.items.length === 0) {
    return fresh(page);
  }

  if (talk.generation !== page.generation) {
    return isReading ? { ...talk, before: null, behind: "session" } : fresh(page);
  }

  if (talk.behind) {
    return isReading ? { ...talk, items: updated(talk.items, page.items) } : fresh(page);
  }

  return joined(talk, page, isReading);
}

function joined(talk: Talk, page: Window, isReading: boolean): Talk {
  const isInPage = idsOf(page.items);
  const start = talk.items.findIndex(({ id }) => isInPage.has(id));
  const older = talk.items.slice(0, Math.max(0, start)).filter(({ id }) => !isInPage.has(id));
  const items = [...older, ...page.items];

  const isFull = fitting(items) < items.length;

  if (start === -1 || (isFull && isReading)) {
    return isReading
      ? { ...talk, items: updated(talk.items, page.items), behind: "steps" }
      : fresh(page);
  }

  const before = older.length === 0 ? page.before : talk.before;

  const next = { ...talk, items, before, starts: startsOf(items, talk, page) };

  return isFull ? withoutOldest(next) : next;
}

const isSame = ({ generation, items, before, behind }: Talk, old: Talk) =>
  generation === old.generation &&
  before === old.before &&
  behind === old.behind &&
  items.length === old.items.length &&
  items.every((item, at) => {
    const { id, kind, text, call } = old.items[at] ?? {};

    return item.id === id && item.kind === kind && item.text === text && item.call === call;
  });

/** Cuts where a page began: only there the cursor is known. */
function withoutOldest(talk: Talk): Talk {
  const least = talk.items.length - fitting(talk.items.toReversed());
  const start = talk.items.findIndex(({ id }, at) => at >= least && talk.starts.has(id));
  const items = talk.items.slice(start);

  return {
    ...talk,
    items,
    before: talk.starts.get(items[0]?.id ?? "") ?? null,
    starts: startsOf(items, talk),
  };
}

function startsOf(items: readonly ChatItem[], talk: Talk, page?: Window): Talk["starts"] {
  const isKept = idsOf(items);
  const first = page?.items[0]?.id;

  return new Map([
    ...[...talk.starts].filter(([id]) => isKept.has(id)),
    ...(page && first !== undefined ? [[first, page.before] as const] : []),
  ]);
}

/** Puts older items first. When the memory is full, newer ones below `near` leave. */
export function withEarlier(talk: Talk, page: Window, near?: string): Talk {
  const known = idsOf(talk.items);
  const older = page.items.filter(({ id }) => !known.has(id));
  const all = [...older, ...talk.items];
  const items = all.slice(0, Math.max(fitting(all), endAt(all, near)));
  const behind = talk.behind ?? (items.length < all.length ? "steps" : undefined);
  const starts = startsOf(items, talk, page);

  return { ...talk, items, before: page.before, starts, ...(behind && { behind }) };
}

const idsOf = (items: readonly ChatItem[]) => new Set(items.map(({ id }) => id));

function updated(items: ChatItem[], newer: ChatItem[]) {
  const byId = new Map(newer.map((item) => [item.id, item]));

  return items.map((item) => byId.get(item.id) ?? item);
}
