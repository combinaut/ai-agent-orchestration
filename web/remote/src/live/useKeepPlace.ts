import { onBeforeUnmount, onBeforeUpdate, onMounted, onUpdated, type ShallowRef } from "vue";

const SCROLLERS = ".kit-push .k-page, .kit-sheet-body";

/** Keeps the text below `part` where it is in a scrolled detail while `part` comes, grows and goes. */
export function useKeepPlace(part: Readonly<ShallowRef<HTMLElement | null>>) {
  let shift = 0;
  /** The browser lowers scrollTop itself when the content gets shorter. */
  let topBefore = 0;
  const scrollerOf = () => part.value?.closest(SCROLLERS);
  const topNow = () => scrollerOf()?.scrollTop ?? 0;

  function follow(top: number, isGoing = false) {
    const scroller = scrollerOf();

    if (!part.value || !scroller) {
      return;
    }

    const next = isGoing ? 0 : shiftBy(part.value, scroller);

    if (top > 0) {
      scroller.scrollTop = top + next - shift;
    }

    shift = next;
  }

  onMounted(() => follow(topNow()));
  onBeforeUpdate(() => {
    topBefore = topNow();
  });
  onUpdated(() => follow(topBefore));
  onBeforeUnmount(() => follow(topNow(), true));
}

/** How far `part` moves what comes after it. */
function shiftBy(part: HTMLElement, scroller: Element) {
  const { scrollTop } = scroller;
  const below = () =>
    (part.nextElementSibling?.getBoundingClientRect().top ?? 0) + scroller.scrollTop;
  const withPart = below();
  part.style.display = "none";
  const without = below();
  part.style.display = "";
  scroller.scrollTop = scrollTop;

  return withPart - without;
}
