import { Filler } from "#app/chat/Filler.ts";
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
  watch,
} from "vue";

interface Options {
  chat: Chat;
  root: Readonly<ShallowRef<HTMLElement | null>>;
  headOf: (id: string) => string | undefined;
}

/** Keeps the place in the page around `root`, and enough words above it. */
export function usePlace(options: Options) {
  const { chat } = options;
  const place = shallowRef<ReturnType<typeof attach>>();
  const stop = new AbortController();

  onMounted(() => {
    place.value = attach(options, stop.signal);
  });
  watch([chat.talk, chat.earlier, chat.isLive], () => place.value?.settle(), { flush: "post" });
  onBeforeUpdate(() => place.value?.keeper.beforeUpdate());
  onUpdated(() => place.value?.keeper.updated());
  onBeforeUnmount(() => stop.abort());

  return {
    isFollowing: computed(() => place.value?.keeper.isFollowing.value ?? true),
    holdForFold: () => place.value?.keeper.holdForFold(),
    goToNow: () => place.value?.keeper.goToNow(),
  };
}

function attach({ chat, root: { value: root }, headOf }: Options, signal: AbortSignal) {
  const page = root?.closest(".k-page");

  if (!root || !page) {
    return undefined;
  }

  const keeper = new Keeper({ chat, root, page, headOf });
  page.addEventListener("scroll", () => keeper.scrolled(), { passive: true, signal });
  const filler = new Filler({ chat, page, signal, near: () => keeper.near() });

  function settle() {
    keeper.settle();
    filler.check();
  }

  const resized = new ResizeObserver(settle);
  resized.observe(page);
  resized.observe(root);
  signal.addEventListener("abort", () => resized.disconnect());

  return { keeper, settle };
}
