import { getCurrentInstance, onBeforeUpdate, onUpdated } from "vue";

interface Anchor {
  scroller: Element;
  id: string;
  top: number;
}

function pickAnchor(node: Element | null | undefined): Anchor | undefined {
  const scroller = node?.closest(".k-page");

  if (!scroller || scroller.scrollTop <= 0) {
    return undefined;
  }

  const limit = scroller.getBoundingClientRect().top + 1;
  const match = [...scroller.querySelectorAll<HTMLElement>("[data-move]")].find(
    (p) => p.getBoundingClientRect().bottom > limit,
  );
  const id = match?.dataset.move;

  return id && match ? { scroller, id, top: match.getBoundingClientRect().top } : undefined;
}

function applyAnchor({ scroller, id, top }: Anchor) {
  const now = [...scroller.querySelectorAll<HTMLElement>("[data-move]")].find(
    (p) => p.dataset.move === id,
  );
  const shift = now ? now.getBoundingClientRect().top - top : 0;

  if (Math.abs(shift) > 0.5) {
    scroller.scrollTop += shift;
  }
}

/** Keeps the first visible item steady when rows above it disappear in a scrolled list. */
export function useAnchor() {
  const vm = getCurrentInstance();
  let saved: Anchor | undefined;

  onBeforeUpdate(() => {
    saved = pickAnchor(vm?.proxy?.$el as Element | null | undefined);
  });

  onUpdated(() => {
    if (saved) {
      applyAnchor(saved);
      saved = undefined;
    }
  });
}
