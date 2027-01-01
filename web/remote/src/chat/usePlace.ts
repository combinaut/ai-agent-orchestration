import { Keeper } from "#app/chat/Keeper.ts";
import type { Chat } from "#app/live/Chat.ts";
import {
  computed,
  onBeforeUnmount,
  onBeforeUpdate,
  onMounted,
  onUpdated,
  shallowRef,
  type ShallowRef,
} from "vue";

interface Options {
  chat: Chat;
  root: Readonly<ShallowRef<HTMLElement | null>>;
  headOf: (id: string) => string | undefined;
}

/** Keeps the place in the page around `root`. */
export function usePlace({ chat, root, headOf }: Options) {
  const keeper = shallowRef<Keeper>();
  const stop = new AbortController();
  const resized = new ResizeObserver(() => keeper.value?.settle());

  onMounted(() => {
    const page = root.value?.closest(".k-page");

    if (root.value && page) {
      const now = new Keeper({ chat, root: root.value, page, headOf });
      keeper.value = now;
      const options = { passive: true, signal: stop.signal };
      page.addEventListener("scroll", () => now.scrolled(), options);
      resized.observe(page);
      resized.observe(root.value);
    }
  });
  onBeforeUpdate(() => keeper.value?.beforeUpdate());
  onUpdated(() => keeper.value?.updated());
  onBeforeUnmount(() => {
    stop.abort();
    resized.disconnect();
  });

  return {
    isFollowing: computed(() => keeper.value?.isFollowing.value ?? true),
    holdForFold: () => keeper.value?.holdForFold(),
    goToNow: () => keeper.value?.goToNow(),
  };
}
