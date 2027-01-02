import type { Talk } from "#app/chat/talk.ts";
import type { Place } from "#app/live/Chat.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";

/** What the phone keeps of all closed conversations together. */
export const KEPT = { chats: 8, items: 4_096, letters: 2 * 1_024 * 1_024 };

export interface KeptChat {
  agent: string;
  seat?: string;
  talk: Talk;
  place: Place;
  /** The newest page, while the words wait for the reader to go to now. */
  newest?: ChatPage;
  openSteps: Set<string>;
}

interface Opened {
  agent: string;
  seat?: string;
  /** The agent is in the list now. */
  isListed: (agent: string) => boolean;
}

const lettersOf = (items: readonly ChatItem[]) =>
  items.reduce((sum, { id, text, call }) => sum + id.length + text.length + (call?.length ?? 0), 0);

/** Holds the words of closed conversations in memory only. They ask for nothing. */
export class Kept {
  /** The one that was closed first comes first. */
  private chats: KeptChat[] = [];

  keep(chat: KeptChat) {
    this.chats = fitting([...this.chats.filter(({ agent }) => agent !== chat.agent), chat]);
  }

  /** Hands over the words of this agent, or of the one that it follows in its seat. */
  take({ agent, seat, isListed }: Opened): KeptChat | undefined {
    const inSeat = this.chats.filter((chat) => chat.seat === seat);
    const found =
      inSeat.find((chat) => chat.agent === agent) ??
      inSeat.findLast((chat) => seat !== undefined && !isListed(chat.agent));
    this.chats = this.chats.filter((chat) => chat !== found);

    return found;
  }

  clear() {
    this.chats = [];
  }
}

function fitting(chats: KeptChat[]) {
  const left = { ...KEPT };
  const isOver = ({ talk, newest }: KeptChat) => {
    const items = [...talk.items, ...(newest?.items ?? [])];
    left.chats -= 1;
    left.items -= items.length;
    left.letters -= lettersOf(items);

    return Math.min(left.chats, left.items, left.letters) < 0;
  };

  return chats.slice(chats.findLastIndex(isOver) + 1);
}
