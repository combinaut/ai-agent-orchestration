import type { Pause } from "#app/live/Live.ts";
import type { SafetyLoad } from "#app/safety/words.ts";
import { limited } from "#app/session/limited.ts";
import type { Session } from "#app/session/Session.ts";
import { computed, onScopeDispose, ref, watch } from "vue";

const SAFETY_LIMIT_MS = 4_000;
const PAUSED: Pause = { text: "Paused until the Mac answers.", reload: false };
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
  private readonly session: Session;
  private isOpen = false;
  private control?: AbortController;

  constructor(session: Session) {
    this.session = session;
  }

  load() {
    this.isOpen = true;
    this.state.value = { kind: "Loading" };
    this.note.value = undefined;

    return this.read();
  }

  stop() {
    this.isOpen = false;
    this.abort();
  }

  /** What is shown stays, marked as old, until the Mac has confirmed the session and answered. */
  follow(isConfirmed: boolean) {
    if (!this.isOpen) {
      return;
    }

    if (isConfirmed) {
      void this.read();
    } else {
      this.abort();
      this.note.value = PAUSED;
    }
  }

  private pauseNow(): Pause | undefined {
    const note = this.note.value;

    return note && { ...note, reload: note.reload || this.session.unreachable.value };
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
      this.note.value = undefined;
    }
  }
}

export function useSafety(session: Session) {
  const feed = new SafetyFeed(session);
  watch(session.isConfirmed, (now) => feed.follow(now), { flush: "sync" });
  onScopeDispose(() => feed.stop());

  return feed;
}
