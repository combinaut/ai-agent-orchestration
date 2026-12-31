export const UNREADABLE = "The Mac sent data that cannot be read.";

/** A pause of live data. `reload` says that the page has stopped trying. */
export interface Pause {
  text: string;
  reload: boolean;
  /** The first try of a visit, before anything failed. */
  connecting?: boolean;
}

export const CONNECTING: Pause = { text: "Connecting…", reload: false, connecting: true };

/** The few words of the title bar for a pause. */
export function barWordOf(pause?: Pause, dataFrom?: number): "connecting" | "offline" | undefined {
  if (!pause || pause.text === UNREADABLE) {
    return undefined;
  }

  if (dataFrom !== undefined && (pause.reload || !pause.connecting)) {
    return "offline";
  }

  return pause.reload ? undefined : "connecting";
}

/** Only these pauses take a place in the page. */
export const needsNotice = (pause?: Pause): boolean =>
  pause !== undefined && (pause.reload || pause.text === UNREADABLE);
