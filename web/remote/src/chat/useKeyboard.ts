import { onBeforeUnmount, onMounted } from "vue";

/** A bar of the browser is lower than this, a keyboard is higher. */
const LEAST_PX = 120;
const OPEN = "kit-typing";

/** Writes only what has changed, as the view can report each frame. Returns the height of the view. */
function endAt({ height, offsetTop }: VisualViewport, shown: number) {
  if (height !== shown) {
    document.documentElement.style.setProperty("--kit-view", `${height}px`);
  }

  if (window.scrollY !== 0 || offsetTop !== 0) {
    window.scrollTo(0, 0);
  }

  return height;
}

/** Ends the page above the keyboard, which covers it in Safari and Chrome. */
export function useKeyboard() {
  const root = document.documentElement;
  const view = window.visualViewport;
  const stop = new AbortController();

  let shown = 0;

  function fit() {
    const height = view && view.scale === 1 ? root.clientHeight - view.height : 0;
    const isOpen = height > LEAST_PX && document.activeElement?.closest(".chat-say") != null;
    root.classList.toggle(OPEN, isOpen);

    if (isOpen && view) {
      shown = endAt(view, shown);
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
