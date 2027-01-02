import { Chat } from "#app/live/Chat.ts";
import { Late } from "#app/live/Late.ts";
import { CONNECTING, needsNotice, type Pause, UNREADABLE } from "#app/live/pause.ts";
import { createTodo, type Todo } from "#app/todo/Todo.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { computed, ref, shallowRef } from "vue";

const RETRY_AFTER_MS = [1_500, 3_000, 6_000];
const OPEN_LIMIT_MS = 8_000;
const PAUSED = "Live updates paused.";
const TIMED_OUT = "Live updates timed out while connecting.";
/** The Mac ends each stream after a minute; a browser alone would wait seconds before the next one. */
const FULL_TIME_MS = 30_000;
const RECONNECTING = "Reconnecting…";
const SCREENS = ["todo", "agents", "prs", "machine"] as const;
type Screen = (typeof SCREENS)[number];

interface Hooks {
  check: () => Promise<unknown>;
  lock: () => void;
  post: (path: string, body: unknown) => Promise<Response>;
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
  /** The pauses that a person sees. Until then the page looks as before. */
  readonly shown = {
    todo: computed(() => this.shownOf("todo")),
    agents: computed(() => this.shownOf("agents")),
    prs: computed(() => this.shownOf("prs")),
    machine: computed(() => this.shownOf("machine")),
  };
  readonly chat: Chat;
  readonly todo: Todo;
  private readonly late = {
    todo: new Late(),
    agents: new Late(),
    prs: new Late(),
    machine: new Late(),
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
  private openedAt = 0;

  constructor(hooks: Hooks) {
    this.hooks = hooks;
    this.chat = new Chat(hooks);
    this.todo = createTodo({
      data: this.data.todo,
      paused: () =>
        !this.source || this.missing.has("todo") || this.pauses.todo.value !== undefined,
      post: hooks.post,
      refresh: () => this.refresh(),
    });
  }

  /** Reopens the stream to pull fresh snapshots without wiping visible data. */
  refresh() {
    if (!this.waiting) {
      this.connect();
    }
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
    this.chat.unlease();
  }

  /** The page is in view, and `start` follows when the Mac has confirmed the session. */
  come() {
    this.say(CONNECTING);
  }

  /** The page is out of view. */
  pause() {
    this.close();
    this.chat.leave();
    this.say(CONNECTING);

    for (const screen of SCREENS) {
      this.late[screen].hold();
    }
  }

  clear() {
    this.close();
    this.chat.clear();
    this.todo.clear();

    for (const screen of SCREENS) {
      this.pauses[screen].value = undefined;
      this.data[screen].value = undefined;
      this.late[screen].end();
    }
  }

  private shownOf(screen: Screen) {
    const pause = this.pauses[screen].value;

    return this.late[screen].isOn.value || needsNotice(pause) ? pause : undefined;
  }

  private open() {
    this.say(this.retries === 0 ? CONNECTING : { text: RECONNECTING, reload: false });
    this.connect();
  }

  private connect() {
    if (document.visibilityState === "hidden") {
      return;
    }

    this.close();
    const source = new EventSource("/api/stream");
    this.source = source;
    this.openedAt = performance.now();
    this.limitOpening();

    for (const screen of SCREENS) {
      source.addEventListener(screen, (event) => {
        if (source === this.source) {
          this.receive(screen, event.data);
        }
      });
    }

    this.carryChat(source);
    source.addEventListener("locked", () => source === this.source && this.hooks.lock());
    source.addEventListener("error", () => source === this.source && this.failed(source));
  }

  private carryChat(source: EventSource) {
    source.addEventListener(
      "chat-lease",
      ({ data }) => source === this.source && this.chat.lease(data),
    );
    source.addEventListener(
      "chat",
      ({ data }) => source === this.source && this.chat.receive(data),
    );
  }

  private failed(source: EventSource) {
    if (source.readyState === EventSource.CLOSED) {
      void this.lost();
    } else {
      this.chat.unlease();
      this.say({ text: RECONNECTING, reload: false });

      if (this.missing.size === 0 && performance.now() - this.openedAt >= FULL_TIME_MS) {
        this.connect();
        return;
      }

      clearTimeout(this.retryTimer);
      this.limitOpening();
    }
  }

  private receive(screen: Screen, text: string) {
    const snapshot = readSnapshot(text);
    const firstOfStream = this.missing.has(screen);
    this.arrived(screen);

    if (!snapshot) {
      this.pauses[screen].value = { text: UNREADABLE, reload: false };
      return;
    }

    const current = this.data[screen].value;

    if (screen === "todo" && !firstOfStream && current && snapshot.rev < current.rev) {
      return;
    }

    this.retries = 0;
    this.data[screen].value = snapshot;
    this.pauses[screen].value = undefined;
    this.late[screen].end();

    if (screen === "todo") {
      this.todo.reconcile(snapshot);
    }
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
    this.say({ text: reason, reload: false });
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
    const next = last ? `Could not reconnect after ${retries} retries.` : RECONNECTING;
    this.say({ text: `${reason} ${next}`, reload: last }, screens);

    return after;
  }

  private say(pause: Pause, screens: Iterable<Screen> = SCREENS) {
    for (const screen of screens) {
      this.pauses[screen].value = pause;
      this.late[screen].wait();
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
