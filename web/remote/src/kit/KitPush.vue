<script setup lang="ts">
import { comeIn } from "#app/kit/comeIn.ts";
import KitBar from "#app/kit/KitBar.vue";
import { type Layers, movePage, standingOf } from "#app/kit/pageMove.ts";
import { type Places, useKeptPlace } from "#app/kit/places.ts";
import { returnFocus } from "#app/kit/returnFocus.ts";
import { useScrolled } from "#app/kit/useScrolled.ts";
import { keepEdge, SwipeBack } from "#app/kit/SwipeBack.ts";
import { kPage } from "konsta/vue";
import { nextTick, useId, useTemplateRef, watch } from "vue";

const props = defineProps<{
  opened: boolean;
  backLabel: string;
  title: string;
  subtitle?: string;
  band?: number;
  /** The page inside, by which its scroll place is kept. */
  name?: string;
  places?: Places;
  /** The page inside puts itself at its place. */
  ownPlace?: boolean;
}>();
const emit = defineEmits<{ close: [] }>();

const heading = useTemplateRef<HTMLElement>("heading");
const panel = useTemplateRef<HTMLElement>("panel");
const shade = useTemplateRef<HTMLElement>("shade");
const id = useId();
const { scrolled, follow } = useScrolled();
let back: Element | null = null;
let speed = 0;
const pageOf = () => panel.value?.querySelector(".k-page");
const putBack = useKeptPlace({
  places: () => props.places,
  name: () => (props.opened && !props.ownPlace ? props.name : undefined),
  scroller: pageOf,
});

function layers(): Layers | undefined {
  const page = panel.value;
  const below = page?.closest("main")?.querySelector<HTMLElement>(":scope > .kit-under") ?? null;

  return page ? { page, below, shade: shade.value } : undefined;
}

const swipe = new SwipeBack({
  opened: () => props.opened,
  layers,
  close(fingerSpeed) {
    speed = fingerSpeed;
    emit("close");
    speed = 0;
  },
});

async function open() {
  back = document.activeElement;
  await nextTick();

  if (putBack()) {
    return;
  }

  if (!props.ownPlace) {
    pageOf()?.scrollTo(0, 0);
  }

  heading.value?.focus({ preventScroll: true });
}

async function close() {
  await nextTick();
  returnFocus(back, panel.value?.closest("main"));
  back = null;
}

async function move(opened: boolean) {
  const parts = layers();
  const from = parts && standingOf(parts);
  const fingerSpeed = speed;
  await (opened ? open() : close());

  if (parts && from) {
    movePage(parts, { from, opened, speed: fingerSpeed });
  }
}

watch(() => props.opened, move, { immediate: true });

defineExpose({ comeIn: () => comeIn(pageOf()) });
</script>

<template>
  <div ref="shade" class="kit-shade" :class="{ 'kit-shade-on': opened }" aria-hidden="true" />
  <div
    ref="panel"
    role="region"
    :aria-labelledby="id"
    :aria-hidden="!opened"
    :inert="!opened"
    tabindex="-1"
    class="kit-push outline-none"
    :class="{ 'kit-push-open': opened }"
    @keydown.esc="emit('close')"
    @pointerdown="swipe.down($event)"
    @pointermove="swipe.move($event)"
    @pointerup="swipe.up($event)"
    @pointercancel="swipe.up($event)"
    @touchstart="keepEdge"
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
      <slot name="state" />
    </kit-bar>
    <k-page class="kit-page" :class="{ 'kit-page-docked': $slots.dock }" @scroll.passive="follow">
      <slot />
    </k-page>
    <div v-if="$slots.dock" class="kit-dock"><slot name="dock" /></div>
  </div>
</template>
