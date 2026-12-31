import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { ref, shallowRef } from "vue";

const RETRY_AFTER_MS = [1_500, 3_000, 6_000];
const OPEN_LIMIT_MS = 8_000;
export const UNREADABLE = "The Mac sent data that cannot be read.";
const PAUSED = "Live updates paused.";
const TIMED_OUT = "Live updates timed out while connecting.";
const SCREENS = ["todo", "agents", "prs", "machine"] as const;
type Screen = (typeof SCREENS)[number];

interface Hooks {
  check: () => Promise<unknown>;
  lock: () => void;
}

/** A pause of the stream. `reload` says that the page has stopped trying. */
export interface Pause {
  text: string;
  reload: boolean;
}

/** Holds the newest snapshot of each live screen and the one stream that brings them. */
export class Live {
  readonly data = {
    todo: shallowRef<TodoSnapshot>(),
    agents: shallowRef<AgentsSnapshot>(),
    prs: shallowRef<PrsSnapshot>(),
    machine: shallowRef<MachineSnapshot>(),
  };
  /** Each screen waits for its own snapshot of the open stream. */
  readonly pauses = {
    todo: ref<Pause>(),
    agents: ref<Pause>(),
    prs: ref<Pause>(),
    machine: ref<Pause>(),
  };
  private readonly hooks: Hooks;
  private source?: EventSource;
  private openTimer?: ReturnType<typeof setTimeout>;
  private retryTimer?: ReturnType<typeof setTimeout>;
  private waiting = false;
  private retries = 0;
  /** The screens that the open stream has not sent yet. */
  private missing = new Set<Screen>(SCREENS);
  private missingRetries = 0;
  private generation = 0;

  constructor(hooks: Hooks) {
    this.hooks = hooks;
  }

  start() {
    if (!this.source && !this.waiting) {
      this.retries = 0;
      this.missingRetries = 0;
      this.open();
    }
  }

  close() {
    this.generation += 1;
    this.waiting = false;
    clearTimeout(this.retryTimer);
    this.stopOpenTimer();
    this.source?.close();
    this.source = undefined;
  }

  /** Marks what is shown as old until `start` brings new data. */
  pause() {
    this.close();
    this.say(PAUSED);
  }

  clear() {
    this.close();

    for (const screen of SCREENS) {
      this.pauses[screen].value = undefined;
      this.data[screen].value = undefined;
    }
  }

  private open() {
    this.say("Connecting…");
    this.connect();
  }

  private connect() {
    if (document.visibilityState === "hidden") {
      return;
    }

    this.close();
    const source = new EventSource("/api/stream");
    this.source = source;
    this.limitOpening();

    for (const screen of SCREENS) {
      source.addEventListener(screen, (event) => {
        if (source === this.source) {
          this.receive(screen, event.data);
        }
      });
    }

    source.addEventListener("locked", () => source === this.source && this.hooks.lock());
    source.addEventListener("error", () => source === this.source && this.failed(source));
  }

  private failed(source: EventSource) {
    if (source.readyState === EventSource.CLOSED) {
      void this.lost();
    } else {
      this.say("Reconnecting…");
      clearTimeout(this.retryTimer);
      this.limitOpening();
    }
  }

  private receive(screen: Screen, text: string) {
    const snapshot = readSnapshot(text);
    this.arrived(screen);

    if (!snapshot) {
      this.pauses[screen].value = { text: UNREADABLE, reload: false };
      return;
    }

    this.retries = 0;
    this.data[screen].value = snapshot;
    this.pauses[screen].value = undefined;
  }

  private arrived(screen: Screen) {
    this.missing.delete(screen);

    if (this.missing.size === 0) {
      this.stopOpenTimer();
      clearTimeout(this.retryTimer);
      this.missingRetries = 0;
    }
  }

  /** The browser may try again by itself several times within one limit. */
  private limitOpening() {
    this.missing = new Set(SCREENS);
    this.openTimer ??= setTimeout(() => this.openingEnded(), OPEN_LIMIT_MS);
  }

  private openingEnded() {
    this.openTimer = undefined;

    if (this.missing.size === SCREENS.length) {
      void this.lost(TIMED_OUT);
    } else {
      this.retryMissing();
    }
  }

  /** The open stream goes on for the other screens until the next one replaces it. */
  private retryMissing() {
    const after = this.sayRetry(TIMED_OUT, this.missingRetries, this.missing);

    if (after !== undefined) {
      this.missingRetries += 1;
      this.retryTimer = setTimeout(() => this.connect(), after);
    }
  }

  private stopOpenTimer() {
    clearTimeout(this.openTimer);
    this.openTimer = undefined;
  }

  private async lost(reason = PAUSED) {
    this.close();
    this.waiting = true;
    this.say(reason);
    const { generation } = this;
    await this.hooks.check();

    if (generation === this.generation) {
      this.retry(reason);
    }
  }

  private retry(reason: string) {
    const after = this.sayRetry(reason, this.retries);

    if (after === undefined) {
      this.waiting = false;
      return;
    }

    this.retries += 1;
    this.retryTimer = setTimeout(() => this.open(), after);
  }

  /** Returns the wait before the next retry, or nothing after the last one. */
  private sayRetry(reason: string, retries: number, screens?: Iterable<Screen>) {
    const after = RETRY_AFTER_MS[retries];
    const last = after === undefined;
    const next = last ? `Could not reconnect after ${retries} retries.` : "Reconnecting…";
    this.say(`${reason} ${next}`, last, screens);

    return after;
  }

  private say(text: string, reload = false, screens: Iterable<Screen> = SCREENS) {
    for (const screen of screens) {
      this.pauses[screen].value = { text, reload };
    }
  }
}

function readSnapshot(text: string) {
  try {
    const snapshot = JSON.parse(text);

    return Number.isInteger(snapshot?.rev) ? snapshot : undefined;
  } catch {
    return undefined;
  }
}
