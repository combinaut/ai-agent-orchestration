import { onBeforeUnmount, onMounted, onUpdated, type ShallowRef } from "vue";

const SCROLLERS = ".kit-push .k-page, .kit-sheet-body";

/** Keeps the text below `part` where it is in a scrolled detail while `part` comes, grows and goes. */
export function useKeepPlace(part: Readonly<ShallowRef<HTMLElement | null>>) {
  let shift = 0;

  function follow(isGoing: boolean) {
    const scroller = part.value?.closest(SCROLLERS);

    if (!part.value || !scroller) {
      return;
    }

    const next = isGoing ? 0 : shiftBy(part.value, scroller);

    if (scroller.scrollTop > 0) {
      scroller.scrollTop += next - shift;
    }

    shift = next;
  }

  onMounted(() => follow(false));
  onUpdated(() => follow(false));
  onBeforeUnmount(() => follow(true));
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
