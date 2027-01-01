import type { ChatEvent } from "#app/types/ChatEvent.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import type { ChatKind } from "#app/types/ChatKind.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";

export const item = (
  id: string,
  kind: ChatKind = "Agent",
  ...[text = `words of ${id}`, call = null]: [text?: string, call?: string | null]
): ChatItem => ({ id, kind, text, call });

export const pageOf = (items: ChatItem[], more: Partial<ChatPage> = {}): ChatPage => ({
  generation: "g1",
  items,
  before: null,
  status: "Testing…",
  ...more,
});

export const eventOf = (page: ChatPage, more: Partial<ChatEvent> = {}): ChatEvent => ({
  lease: "lease-1",
  epoch: 1,
  agent: "work-1",
  row: "work-1",
  page,
  ...more,
});
