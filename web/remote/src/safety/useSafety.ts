import { Late } from "#app/live/Late.ts";
import { needsNotice, type Pause } from "#app/live/pause.ts";
import type { SafetyLoad } from "#app/safety/words.ts";
import { limited } from "#app/session/limited.ts";
import type { Session } from "#app/session/Session.ts";
import { computed, onScopeDispose, ref, watch } from "vue";

const SAFETY_LIMIT_MS = 4_000;
const PAUSED: Pause = {
  text: "Paused until the Mac answers.",
  reload: false,
  connecting: true,
};
const FAILED: Pause = { text: "Could not update safety data.", reload: true };

async function fetchSafety(control: AbortController, session: Session): Promise<SafetyLoad> {
  try {
    const response = await limited("/api/safety", { limit: SAFETY_LIMIT_MS, control });

    if (response.status === 401) {
      session.lock();
      return { kind: "Failed" };
    }

    return response.ok ? { kind: "Loaded", data: await response.json() } : { kind: "Failed" };
  } catch {
    return { kind: "Failed" };
  }
}

/** Loads `/api/safety` on demand with a single in-flight request and timeout. */
class SafetyFeed {
  readonly state = ref<SafetyLoad>({ kind: "Loading" });
  readonly pause = computed(() => this.pauseNow());
  private readonly note = ref<Pause>();
  private readonly late = new Late();
  private readonly session: Session;
  private isOpen = false;
  private control?: AbortController;

  constructor(session: Session) {
    this.session = session;
  }

  load() {
    this.isOpen = true;
    this.state.value = { kind: "Loading" };
    this.clearNote();

    return this.read();
  }

  stop() {
    this.isOpen = false;
    this.late.hold();
    this.abort();
  }

  /** What is shown stays, marked as old, until the Mac has confirmed the session and answered. */
  follow(isConfirmed: boolean) {
    if (!isConfirmed) {
      this.abort();
      this.note.value = PAUSED;
    } else if (this.isOpen) {
      void this.read();
    }
  }

  /** What is old gets its mark only after a wait in view. */
  look(isAway: boolean) {
    if (isAway) {
      this.late.hold();
    } else if (this.note.value) {
      this.late.wait();
    }
  }

  private pauseNow(): Pause | undefined {
    const note = this.note.value;
    const pause = note && {
      ...note,
      reload: note.reload || (!this.session.isAway.value && this.session.unreachable.value),
    };

    return this.late.isOn.value || needsNotice(pause) ? pause : undefined;
  }

  private clearNote() {
    this.note.value = undefined;
    this.late.end();
  }

  private abort() {
    this.control?.abort();
    this.control = undefined;
  }

  private async read() {
    this.abort();
    const control = new AbortController();
    this.control = control;
    const result = await fetchSafety(control, this.session);

    if (this.control === control) {
      this.control = undefined;
      this.show(result);
    }
  }

  private show(result: SafetyLoad) {
    if (result.kind === "Failed" && this.state.value.kind === "Loaded") {
      this.note.value = FAILED;
    } else {
      this.state.value = result;
      this.clearNote();
    }
  }
}

export function useSafety(session: Session) {
  const feed = new SafetyFeed(session);
  watch(session.isConfirmed, (now) => feed.follow(now), { flush: "sync" });
  watch(session.isAway, (now) => feed.look(now), { flush: "sync" });
  onScopeDispose(() => feed.stop());

  return feed;
}
