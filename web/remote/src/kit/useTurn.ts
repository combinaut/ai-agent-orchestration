import { onScopeDispose } from "vue";

const SCROLLERS = ".k-page, .kit-sheet-body";

/** A conversation keeps its own place. */
const isOurs = (part: Element) => part.matches(SCROLLERS) && !part.querySelector(".chat");

interface Place {
  part: Element;
  /** How much of the part lies above the line, from 0 to 1. */
  share: number;
  scrollTop: number;
}

/** The height under the bar where the visible text of a scroller begins. */
function lineOf(scroller: Element) {
  const bar = parseFloat(getComputedStyle(scroller).scrollPaddingTop) || 0;

  return scroller.getBoundingClientRect().top + bar;
}

/** The innermost part that stands on the line, or else the first one below it. */
function partAt(scroller: Element, line: number) {
  const nextIn = (part: Element) =>
    [...part.children].find((child) => child.getBoundingClientRect().bottom > line);
  let found = nextIn(scroller);

  for (let inner = found; inner; inner = nextIn(inner)) {
    found = inner;
  }

  return found;
}

function placeOf(scroller: Element): Place | undefined {
  const { scrollTop } = scroller;
  const line = lineOf(scroller);
  const part = scrollTop > 0 ? partAt(scroller, line) : undefined;

  if (!part) {
    return undefined;
  }

  const { top, height } = part.getBoundingClientRect();

  return { part, share: Math.max(0, line - top) / Math.max(1, height), scrollTop };
}

function putBack(scroller: Element, place: Place) {
  const { top, height } = place.part.getBoundingClientRect();
  scroller.scrollTop += top + place.share * height - lineOf(scroller);
  place.scrollTop = scroller.scrollTop;
}

/** Keeps the first visible text of every scrolled page and sheet when the phone is turned. */
export function useTurn() {
  const places = new WeakMap<Element, Place | undefined>();
  let width = innerWidth;

  function note({ target }: Event) {
    if (!(target instanceof Element) || !isOurs(target) || innerWidth !== width) {
      return;
    }

    if (places.get(target)?.scrollTop !== target.scrollTop) {
      places.set(target, placeOf(target));
    }
  }

  function turn() {
    if (innerWidth === width) {
      return;
    }

    width = innerWidth;

    for (const scroller of document.querySelectorAll(SCROLLERS)) {
      const place = places.get(scroller);

      if (place?.part.isConnected) {
        putBack(scroller, place);
      }
    }
  }

  document.addEventListener("scroll", note, { capture: true, passive: true });
  addEventListener("resize", turn);
  onScopeDispose(() => {
    document.removeEventListener("scroll", note, { capture: true });
    removeEventListener("resize", turn);
  });
}
