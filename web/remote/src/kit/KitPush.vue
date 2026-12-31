<script setup lang="ts">
import KitBar from "#app/kit/KitBar.vue";
import { returnFocus } from "#app/kit/returnFocus.ts";
import { useScrolled } from "#app/kit/useScrolled.ts";
import { kPage } from "konsta/vue";
import { computed, nextTick, ref, useId, useTemplateRef, watch } from "vue";

const EDGE_PX = 36;
const CLOSE_AFTER_PX = 80;

const props = defineProps<{
  opened: boolean;
  backLabel: string;
  title: string;
  subtitle?: string;
  band?: number;
}>();
const emit = defineEmits<{ close: [] }>();

const heading = useTemplateRef<HTMLElement>("heading");
const panel = useTemplateRef<HTMLElement>("panel");
const id = useId();
const { scrolled, follow } = useScrolled();
const dragX = ref(0);
let finger: number | undefined;
let startX: number | undefined;
let startY: number | undefined;
let locked = false;
let back: Element | null = null;

const dragStyle = computed(() =>
  dragX.value > 0 ? { transform: `translateX(${dragX.value}px)`, transition: "none" } : undefined,
);

async function open() {
  back = document.activeElement;
  await nextTick();
  panel.value?.querySelector(".k-page")?.scrollTo(0, 0);
  heading.value?.focus({ preventScroll: true });
}

async function close() {
  endSwipe();
  await nextTick();
  returnFocus(back, panel.value?.closest("main"));
  back = null;
}

function endSwipe() {
  finger = undefined;
  startX = undefined;
  startY = undefined;
  locked = false;
  dragX.value = 0;
}

watch(
  () => props.opened,
  function move(opened) {
    return opened ? open() : close();
  },
  { immediate: true },
);

function onDown(event: PointerEvent) {
  if (!props.opened || !event.isPrimary || event.clientX > EDGE_PX) {
    return;
  }

  finger = event.pointerId;
  startX = event.clientX;
  startY = event.clientY;
  locked = false;
}

/** The browser takes a swipe over for its own back gesture or for a scroll. */
function onCancel(event: PointerEvent) {
  if (event.pointerId === finger) {
    endSwipe();
  }
}

function lockGesture(dx: number, dy: number) {
  const absY = Math.abs(dy);

  if (absY > 12 && absY > dx) {
    startX = undefined;
    return;
  }

  if (dx > 10 && dx > absY * 1.3) {
    locked = true;
  }
}

function onMove(event: PointerEvent) {
  if (event.pointerId !== finger || startX === undefined || startY === undefined) {
    return;
  }

  const dx = event.clientX - startX;
  const dy = event.clientY - startY;

  if (!locked) {
    lockGesture(dx, dy);

    if (locked) {
      panel.value?.setPointerCapture(event.pointerId);
    }
  }

  if (locked) {
    dragX.value = Math.max(0, dx);
  }
}

function onUp(event: PointerEvent) {
  if (event.pointerId !== finger) {
    return;
  }

  const shouldClose = locked && dragX.value >= CLOSE_AFTER_PX;
  endSwipe();

  if (shouldClose) {
    emit("close");
  }
}
</script>

<template>
  <div
    ref="panel"
    role="region"
    :aria-labelledby="id"
    :aria-hidden="!opened"
    :inert="!opened"
    tabindex="-1"
    class="kit-push outline-none"
    :class="{ 'kit-push-open': opened }"
    :style="dragStyle"
    @keydown.esc="emit('close')"
    @pointerdown="onDown"
    @pointermove="onMove"
    @pointerup="onUp"
    @pointercancel="onCancel"
  >
    <kit-bar :back-label="backLabel" :scrolled="scrolled" @back="emit('close')">
      <div
        class="kit-bar-names"
        :class="band !== undefined ? ['kit-bar-banded', `band-${band}`] : undefined"
      >
        <h2 :id="id" ref="heading" tabindex="-1" class="kit-focus-target kit-bar-title">
          {{ title }}
        </h2>
        <div v-if="subtitle || $slots.sub" class="kit-bar-sub">
          <span v-if="subtitle" class="truncate">{{ subtitle }}</span>
          <span v-if="$slots.sub && subtitle" aria-hidden="true">·</span>
          <slot name="sub" />
        </div>
      </div>
    </kit-bar>
    <k-page class="kit-page" @scroll.passive="follow">
      <slot />
    </k-page>
  </div>
</template>
