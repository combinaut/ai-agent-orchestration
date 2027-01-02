import type { ChatEvent } from "#app/types/ChatEvent.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import type { ChatKind } from "#app/types/ChatKind.ts";

const KINDS: Record<ChatKind, true> = {
  Owner: true,
  Agent: true,
  Event: true,
  Unknown: true,
  Command: true,
  Output: true,
  Diff: true,
  Question: true,
  Gap: true,
  Handover: true,
};

const isText = (value: unknown) => typeof value === "string";
const isTextOrNull = (value: unknown) => value === null || isText(value);

const isItem = (item: Partial<ChatItem> | null) =>
  isText(item?.id) &&
  isText(item.text) &&
  isText(item.kind) &&
  Object.hasOwn(KINDS, item.kind) &&
  isTextOrNull(item.call);

/** Returns nothing for an event that breaks the contract. */
export function readChat(text: string): ChatEvent | undefined {
  try {
    const event = JSON.parse(text);
    const { generation, items, before, status } = event.page;
    const isWhole =
      [event.lease, event.agent, generation, status].every(isText) &&
      Number.isInteger(event.epoch) &&
      isTextOrNull(event.row) &&
      isTextOrNull(before) &&
      ["undefined", "boolean"].includes(typeof event.can_send) &&
      items.every(isItem);

    return isWhole ? event : undefined;
  } catch {
    return undefined;
  }
}
