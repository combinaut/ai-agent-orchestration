<script setup lang="ts">
import { kSheet } from "konsta/vue";
import { nextTick, ref, useId, useTemplateRef, watch } from "vue";

const CLOSE_AFTER_PX = 80;

const props = defineProps<{ opened: boolean; title: string }>();
const emit = defineEmits<{ close: [] }>();
const heading = useTemplateRef<HTMLElement>("heading");
const body = useTemplateRef<HTMLElement>("body");
const id = useId();
const grabbedAt = ref<number>();
let back: Element | null = null;

async function open() {
  back = document.activeElement;
  await nextTick();
  body.value?.scrollTo(0, 0);
  heading.value?.focus();
}

async function close() {
  await nextTick();

  if (back instanceof HTMLElement && back.isConnected) {
    back.focus();
  }

  back = null;
}

watch(
  () => props.opened,
  function move(opened) {
    return opened ? open() : close();
  },
  { immediate: true },
);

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
  <div class="h-full" :inert="opened"><slot name="page" /></div>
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
      class="flex max-h-[85dvh] flex-col pb-safe-4 min-[700px]:mx-auto min-[700px]:max-w-xl"
      @backdropclick="emit('close')"
    >
      <div class="relative flex-none px-safe-4 text-end">
        <div
          class="kit-grab absolute inset-y-0 left-1/2 w-24 -translate-x-1/2 touch-none pt-2"
          aria-hidden="true"
          @pointerdown="grab"
          @pointerup="release"
          @pointercancel="grabbedAt = undefined"
        >
          <div class="mx-auto h-1 w-9 rounded-full bg-black/30 dark:bg-white/40" />
        </div>
        <button type="button" class="kit-link min-h-11 min-w-11" @click="emit('close')">
          Close
        </button>
      </div>
      <div ref="body" class="min-h-0 overflow-y-auto">
        <h2
          :id="id"
          ref="heading"
          tabindex="-1"
          class="px-safe-4 text-xl font-bold wrap-anywhere outline-none"
        >
          {{ title }}
        </h2>
        <slot />
      </div>
    </k-sheet>
  </div>
</template>
