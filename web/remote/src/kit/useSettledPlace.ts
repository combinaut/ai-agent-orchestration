import { getCurrentInstance, onMounted, onScopeDispose, ref } from "vue";

async function settle(place: Element) {
  const animations: Animation[] = [];
  for (let part: Element | null = place; part; part = part.parentElement) {
    animations.push(...part.getAnimations());
    if (part.matches(".kit-under")) {
      const covers = part.parentElement?.querySelectorAll(":scope > [inert]");
      covers?.forEach((cover) => animations.push(...cover.getAnimations({ subtree: true })));
    }
  }
  const moving = animations.filter((a) => a.effect?.getComputedTiming().endTime !== Infinity);
  await Promise.allSettled(moving.map((a) => a.finished));
}

function observePlace(place: Element, expose: (ready: boolean) => void) {
  let frame: number;
  let generation = 0;
  function check() {
    const current = ++generation;
    cancelAnimationFrame(frame);
    expose(false);
    if (place.closest("[inert]")) {
      return;
    }
    frame = requestAnimationFrame(async () => {
      await settle(place);
      if (current === generation) {
        expose(true);
      }
    });
  }
  const observer = new MutationObserver(check);
  for (let part: Element | null = place; part; part = part.parentElement) {
    observer.observe(part, { attributeFilter: ["inert"] });
  }
  check();
  return () => {
    generation++;
    observer.disconnect();
    cancelAnimationFrame(frame);
  };
}

/** A place is exposed when no ancestor is inert and its layers have settled. */
export function useSettledPlace() {
  const instance = getCurrentInstance();
  const exposed = ref(false);
  let stop: (() => void) | undefined;
  onMounted(() => {
    const place = (instance?.proxy?.$el as Node | undefined)?.parentElement;
    if (place) {
      stop = observePlace(place, (ready) => {
        exposed.value = ready;
      });
    }
  });
  onScopeDispose(() => stop?.());
  return exposed;
}
