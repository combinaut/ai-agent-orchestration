import type { Answer } from "#app/session/Session.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { ref, shallowRef } from "vue";

const RETRY_AFTER_MS = [1_500, 3_000, 6_000];
const OPEN_LIMIT_MS = 8_000;
const SCREENS = ["todo", "agents", "prs", "machine"] as const;
type Screen = (typeof SCREENS)[number];

interface Hooks {
  check: () => Promise<Answer>;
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
  private generation = 0;

  constructor(hooks: Hooks) {
    this.hooks = hooks;
  }

  start() {
    if (!this.source && !this.waiting) {
      this.retries = 0;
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

  clear() {
    this.close();

    for (const screen of SCREENS) {
      this.pauses[screen].value = undefined;
      this.data[screen].value = undefined;
    }
  }

  private open() {
    if (document.visibilityState === "hidden") {
      return;
    }

    this.close();
    this.say("Connecting…");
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
      this.limitOpening();
    }
  }

  private receive(screen: Screen, text: string) {
    const snapshot = readSnapshot(text);

    if (!snapshot) {
      this.pauses[screen].value = { text: "The Mac sent data that cannot be read.", reload: false };
      return;
    }

    this.stopOpenTimer();
    this.retries = 0;
    this.data[screen].value = snapshot;
    this.pauses[screen].value = undefined;
  }

  /** The browser may try again by itself several times within one limit. */
  private limitOpening() {
    this.openTimer ??= setTimeout(
      () => void this.lost("Live updates timed out while connecting."),
      OPEN_LIMIT_MS,
    );
  }

  private stopOpenTimer() {
    clearTimeout(this.openTimer);
    this.openTimer = undefined;
  }

  private async lost(reason?: string) {
    this.close();
    this.waiting = true;
    this.say(reason ?? "Reconnecting…");
    const { generation } = this;
    const answer = await this.hooks.check();

    if (generation === this.generation) {
      this.retry(reason ?? reasonOf(answer));
    }
  }

  private retry(reason: string) {
    const after = RETRY_AFTER_MS[this.retries];

    if (after === undefined) {
      this.waiting = false;
      this.say(`${reason} Could not reconnect after ${this.retries} retries.`, true);
      return;
    }

    this.retries += 1;
    this.say(`${reason} Reconnecting…`);
    this.retryTimer = setTimeout(() => this.open(), after);
  }

  private say(text: string, reload = false) {
    for (const screen of SCREENS) {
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

const reasonOf = (answer: Answer) =>
  answer === "in"
    ? "Live updates are running in another tab on this device."
    : "Live updates paused.";
