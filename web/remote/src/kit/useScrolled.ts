import { ref } from "vue";

const FIRST_PX = 14;
const FADE_PX = 26;

/** How far the ground of a bar has come in over the text that scrolls under it, from 0 to 1. */
export function useScrolled() {
  const scrolled = ref(0);

  function follow({ target }: Event) {
    if (target instanceof Element) {
      const shown = (target.scrollTop - FIRST_PX) / FADE_PX;
      scrolled.value = Math.max(0, Math.min(1, shown));
    }
  }

  return { scrolled, follow };
}
