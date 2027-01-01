import { onBeforeUnmount, onMounted } from "vue";

/** A bar of the browser is lower than this, a keyboard is higher. */
const LEAST_PX = 120;
const OPEN = "kit-typing";

/** Ends the page above the keyboard, which covers it in Safari and Chrome. */
export function useKeyboard() {
  const root = document.documentElement;
  const view = window.visualViewport;
  const stop = new AbortController();

  function fit() {
    const height = view && view.scale === 1 ? root.clientHeight - view.height : 0;
    const isOpen = height > LEAST_PX && document.activeElement instanceof HTMLTextAreaElement;
    root.classList.toggle(OPEN, isOpen);

    if (isOpen && view) {
      root.style.setProperty("--kit-view", `${view.height}px`);
      window.scrollTo(0, 0);
    }
  }

  onMounted(() => {
    for (const name of ["resize", "scroll"]) {
      view?.addEventListener(name, fit, { signal: stop.signal });
    }
  });
  onBeforeUnmount(() => {
    stop.abort();
    root.classList.remove(OPEN);
  });

  return { fit };
}
