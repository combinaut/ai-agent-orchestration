import { type Pause, UNREADABLE } from "#app/live/Live.ts";

/** A pause that the bar says in a few words, because the rows are still there. */
export const isOffline = (pause?: Pause, dataFrom?: number): boolean =>
  pause !== undefined && Boolean(dataFrom) && pause.text !== UNREADABLE;
