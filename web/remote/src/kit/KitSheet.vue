<script setup lang="ts">
import { returnFocus } from "#app/kit/returnFocus.ts";
import { kSheet } from "konsta/vue";
import { nextTick, onScopeDispose, ref, useId, useTemplateRef, watch } from "vue";

const CLOSE_AFTER_PX = 80;
const LIGHT_SURFACE = "#f2f2f7";
const LIGHT_DIMMED = "#79797c";

const props = defineProps<{ opened: boolean; title: string }>();
const emit = defineEmits<{ close: [] }>();
const heading = useTemplateRef<HTMLElement>("heading");
const body = useTemplateRef<HTMLElement>("body");
const page = useTemplateRef<HTMLElement>("page");
const id = useId();
const grabbedAt = ref<number>();
let back: Element | null = null;

function syncChrome(opened: boolean) {
  document.documentElement.classList.toggle("kit-sheet-open", opened);
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"][media*="light"]');

  if (meta) {
    const next = meta.cloneNode(false) as HTMLMetaElement;
    next.content = opened ? LIGHT_DIMMED : LIGHT_SURFACE;
    meta.replaceWith(next);
  }
}

async function open() {
  back = document.activeElement;
  syncChrome(true);
  await nextTick();
  body.value?.scrollTo(0, 0);
  heading.value?.focus({ preventScroll: true });
}

async function close() {
  syncChrome(false);
  await nextTick();
  returnFocus(back, page.value?.querySelector("main"));
  back = null;
}

watch(
  () => props.opened,
  function move(opened) {
    return opened ? open() : close();
  },
  { immediate: true },
);

onScopeDispose(() => syncChrome(false));

function grab(event: PointerEvent) {
  grabbedAt.value = event.clientY;

  if (event.currentTarget instanceof HTMLElement) {
    event.currentTarget.setPointerCapture(event.pointerId);
  }
}

function release(event: PointerEvent) {
  const from = grabbedAt.value;
  grabbedAt.value = undefined;

  if (from !== undefined && event.clientY - from > CLOSE_AFTER_PX) {
    emit("close");
  }
}
</script>

<template>
  <div ref="page" class="kit-under h-full" :class="{ 'kit-covered': opened }" :inert="opened">
    <slot name="page" />
  </div>
  <div
    role="dialog"
    aria-modal="true"
    :aria-labelledby="id"
    :inert="!opened"
    tabindex="-1"
    class="kit-sheet outline-none"
    @keydown.esc="emit('close')"
  >
    <k-sheet
      :opened="opened"
      class="kit-sheet-card flex max-h-[85dvh] flex-col min-[700px]:mx-auto min-[700px]:max-w-xl"
      @backdropclick="emit('close')"
    >
      <div
        class="kit-grab flex-none touch-none pt-2 pb-1"
        aria-hidden="true"
        @pointerdown="grab"
        @pointerup="release"
        @pointercancel="grabbedAt = undefined"
      >
        <div class="mx-auto h-[5px] w-9 rounded-full bg-black/20 dark:bg-white/30" />
      </div>
      <div class="flex flex-none items-start justify-between gap-3 pt-1 px-safe-4 pb-2.5">
        <h2
          :id="id"
          ref="heading"
          tabindex="-1"
          class="kit-focus-target min-w-0 flex-1 pt-1.5 text-[1.25rem] leading-snug font-bold wrap-anywhere"
        >
          {{ title }}
        </h2>
        <button type="button" aria-label="Close" class="kit-close" @click="emit('close')">
          <span class="kit-close-pill" aria-hidden="true">
            <svg
              viewBox="0 0 16 16"
              class="size-3.5 stroke-current stroke-[2.2] [stroke-linecap:round]"
            >
              <path d="M3.5 3.5l9 9M12.5 3.5l-9 9" />
            </svg>
          </span>
        </button>
      </div>
      <div ref="body" class="kit-sheet-body min-h-0 overflow-y-auto">
        <slot />
      </div>
    </k-sheet>
  </div>
</template>
