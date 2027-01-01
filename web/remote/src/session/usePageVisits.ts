import { onScopeDispose } from "vue";

interface Visits {
  come: () => void;
  leave: () => void;
}

/** Calls `come` once for each time the page is in view, `leave` once when it is hidden or left. */
export function usePageVisits({ come, leave }: Visits) {
  const stop = new AbortController();
  const { signal } = stop;
  let here = false;

  function move(visible: boolean) {
    if (visible !== here) {
      here = visible;
      (visible ? come : leave)();
    }
  }

  const look = () => move(document.visibilityState !== "hidden");
  document.addEventListener("visibilitychange", look, { signal });
  addEventListener("pageshow", look, { signal });
  addEventListener("pagehide", () => move(false), { signal });
  onScopeDispose(() => {
    stop.abort();
    move(false);
  });
  look();
}
