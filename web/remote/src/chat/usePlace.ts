import { Filler } from "#app/chat/Filler.ts";
import { Keeper } from "#app/chat/Keeper.ts";
import type { Chat } from "#app/live/Chat.ts";
import {
  computed,
  nextTick,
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
  // After the update, when the page stands at its place.
  watch(
    [chat.talk, chat.earlier, chat.isProven],
    () => nextTick(() => place.value?.filler.check()),
    {
      flush: "post",
    },
  );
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

  const filler = new Filler({ chat, page, signal, near: (): string | undefined => keeper.near() });
  const isTouched = (): boolean => filler.isTouched;
  const keeper = new Keeper({ chat, root, page, isTouched, headOf });
  page.addEventListener("scroll", () => keeper.scrolled(), { passive: true, signal });
  filler.onLift = () => keeper.resized();

  const resized = new ResizeObserver(() => {
    keeper.resized();
    filler.check();
  });
  resized.observe(page);
  resized.observe(root);
  signal.addEventListener("abort", () => resized.disconnect());

  return { keeper, filler };
}
