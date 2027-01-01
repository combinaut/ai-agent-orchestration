<script setup lang="ts">
import { dimEdges } from "#app/kit/edges.ts";
import { returnFocus } from "#app/kit/returnFocus.ts";
import { opacityOf, placeOf, fade, spring } from "#app/kit/spring.ts";
import { SheetDrag } from "#app/kit/SheetDrag.ts";
import { nextTick, onScopeDispose, useId, useTemplateRef, watch } from "vue";

const props = defineProps<{
  opened: boolean;
  title: string;
  /** The title is a whole text to read. */
  reading?: boolean;
}>();
const emit = defineEmits<{ close: [] }>();
const heading = useTemplateRef<HTMLElement>("heading");
const body = useTemplateRef<HTMLElement>("body");
const page = useTemplateRef<HTMLElement>("page");
const card = useTemplateRef<HTMLElement>("card");
const veil = useTemplateRef<HTMLElement>("veil");
const id = useId();
let back: Element | null = null;
let speed = 0;

const parts = () => (card.value && veil.value ? { card: card.value, veil: veil.value } : undefined);

const drag = new SheetDrag({
  opened: () => props.opened,
  parts,
  close(fingerSpeed) {
    speed = fingerSpeed;
    emit("close");
    speed = 0;
  },
});

async function open() {
  back = document.activeElement;
  dimEdges(true);
  await nextTick();
  body.value?.scrollTo(0, 0);
  heading.value?.focus({ preventScroll: true });
}

async function close() {
  dimEdges(false);
  await nextTick();
  returnFocus(back, page.value?.querySelector("main"));
  back = null;
}

async function move(opened: boolean) {
  const sheet = parts();
  const from = sheet && { y: placeOf(sheet.card, "y"), veil: opacityOf(sheet.veil) };
  const fingerSpeed = speed;
  await (opened ? open() : close());

  if (sheet && from) {
    const below = sheet.card.offsetHeight + 30;
    const way = opened ? { to: 0, response: 0.36, damping: 0.88 } : { to: below, response: 0.32 };
    spring(sheet.card, { axis: "y", from: Math.min(below, from.y), speed: fingerSpeed, ...way });
    sheet.card.style.transform = "";
    fade(sheet.veil, from.veil, opened ? 300 : 240);
  }
}

watch(() => props.opened, move, { immediate: true });
onScopeDispose(() => dimEdges(false));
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
    <div ref="veil" class="kit-veil" @click="emit('close')" />
    <div
      ref="card"
      class="kit-sheet-card"
      @touchstart.passive="drag.touchStart($event)"
      @touchmove="drag.touchMove($event)"
      @touchend="drag.end($event)"
      @touchcancel="drag.end($event)"
    >
      <div class="kit-grab" aria-hidden="true" @pointerdown="drag.handle($event)">
        <div class="mx-auto h-[5px] w-9 rounded-full bg-(--kit-soft) opacity-40" />
      </div>
      <div class="kit-sheet-state"><slot name="state" /></div>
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
      <div ref="body" class="kit-sheet-body">
        <slot name="above" />
        <h2
          :id="id"
          ref="heading"
          tabindex="-1"
          class="kit-focus-target kit-sheet-title"
          :class="{ 'kit-sheet-reading': reading }"
        >
          {{ title }}
        </h2>
        <slot />
      </div>
    </div>
  </div>
</template>
