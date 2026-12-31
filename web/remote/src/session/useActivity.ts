import { onScopeDispose } from "vue";

/** The page's own data can cause a "scroll", so the inputs that scroll count in its place. */
const INPUTS = ["pointerdown", "click", "keydown", "wheel"];

/** Calls `used` for each input of a person anywhere on the page. */
export function useActivity(used: () => void) {
  const stop = new AbortController();
  const options = { capture: true, passive: true, signal: stop.signal };

  for (const input of INPUTS) {
    addEventListener(input, (event) => event.isTrusted && used(), options);
  }

  onScopeDispose(() => stop.abort());
}
