import type { SafetyLoad } from "#app/safety/words.ts";
import { limited } from "#app/session/limited.ts";
import type { Session } from "#app/session/Session.ts";
import { onScopeDispose, ref } from "vue";

const SAFETY_LIMIT_MS = 4_000;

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
export function useSafety(session: Session) {
  const state = ref<SafetyLoad>({ kind: "Loading" });
  let control: AbortController | undefined;
  let generation = 0;

  function stop() {
    generation += 1;
    control?.abort();
    control = undefined;
  }

  async function load() {
    stop();
    state.value = { kind: "Loading" };
    const current = generation;
    const next = new AbortController();
    control = next;
    const result = await fetchSafety(next, session);

    if (current === generation) {
      control = undefined;
      state.value = result;
    }
  }

  onScopeDispose(stop);

  return { state, load, stop };
}
