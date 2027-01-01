<script setup lang="ts" generic="Name extends string">
import { filledIcons, type IconName } from "#app/kit/icons.ts";
import KitIcon from "#app/kit/KitIcon.vue";
import { put, spring } from "#app/kit/spring.ts";
import { onMounted, ref, useTemplateRef, watch } from "vue";

export interface Tab<Of extends string> {
  name: Of;
  label: string;
  icon: IconName;
  count?: number;
  alert?: boolean;
}

const SLIDE_AFTER_PX = 9;
const PILL = { axis: "x", response: 0.36, damping: 0.8 } as const;

const { tabs, active } = defineProps<{ tabs: readonly Tab<Name>[]; active: Name }>();
const emit = defineEmits<{ pick: [name: Name] }>();

const bar = useTemplateRef<HTMLElement>("bar");
const pill = useTemplateRef<HTMLElement>("pill");
/** The tab under a finger that slides along the bar. */
const over = ref<Name>();
let finger: { id: number; startX: number } | undefined;
let slid = false;

const countText = (count: number) => (count > 99 ? "99+" : String(count));
const indexOf = (name: Name) => tabs.findIndex((tab) => tab.name === name);
const isOn = (name: Name) => name === (over.value ?? active);

/** In percent of the pill, which is as wide as one tab: it holds after a turn of the phone. */
function rest() {
  if (pill.value) {
    pill.value.style.transform = `translateX(${indexOf(active) * 100}%)`;
  }
}

function movePill() {
  if (pill.value) {
    spring(pill.value, { ...PILL, to: indexOf(active) * pill.value.offsetWidth });
    rest();
  }
}

onMounted(rest);
watch(() => tabs.length, rest, { flush: "post" });
watch(() => active, movePill, { flush: "post" });

function onDown(event: PointerEvent) {
  if (event.isPrimary) {
    slid = false;
    finger = { id: event.pointerId, startX: event.clientX };
  }
}

function onMove(event: PointerEvent) {
  if (event.pointerId !== finger?.id) {
    return;
  }

  if (!slid && Math.abs(event.clientX - finger.startX) >= SLIDE_AFTER_PX) {
    slid = true;
    bar.value?.setPointerCapture(event.pointerId);
  }

  if (slid) {
    slide(event.clientX);
  }
}

function slide(clientX: number) {
  if (!bar.value || !pill.value) {
    return;
  }

  const width = pill.value.offsetWidth;
  const wanted = clientX - bar.value.getBoundingClientRect().left - width / 2;
  const px = Math.max(0, Math.min(width * (tabs.length - 1), wanted));
  put(pill.value, "x", px);
  over.value = tabs[Math.round(px / width)]?.name;
}

function onUp(event: PointerEvent) {
  if (event.pointerId !== finger?.id) {
    return;
  }

  const target = over.value;
  finger = undefined;
  over.value = undefined;

  if (event.type === "pointerup" && target !== undefined && target !== active) {
    emit("pick", target);
  } else if (slid) {
    movePill();
  }
}

/** The end of a slide is no tap. */
function onClick(event: MouseEvent) {
  if (slid && event.detail > 0) {
    event.stopPropagation();
  }

  slid = false;
}
</script>

<template>
  <nav class="kit-tabs" aria-label="Screens">
    <div
      ref="bar"
      class="kit-tabs-in"
      @pointerdown="onDown"
      @pointermove="onMove"
      @pointerup="onUp"
      @pointercancel="onUp"
      @click.capture="onClick"
    >
      <span ref="pill" class="kit-pill" :style="{ width: `${100 / tabs.length}%` }" />
      <button
        v-for="tab in tabs"
        :key="tab.name"
        type="button"
        :class="{ 'kit-tab-on': isOn(tab.name) }"
        :aria-current="tab.name === active ? 'page' : undefined"
        @click="emit('pick', tab.name)"
      >
        <span class="kit-tab-icon" aria-hidden="true">
          <kit-icon :name="tab.icon" class="kit-tab-thin" />
          <svg class="kit-tab-full" viewBox="0 0 24 24">
            <path class="kit-tab-solid" :d="filledIcons[tab.icon]?.solid" />
            <path :d="filledIcons[tab.icon]?.line" />
            <path class="kit-tab-cut" :d="filledIcons[tab.icon]?.cut" />
          </svg>
        </span>
        <span class="kit-tab-label">
          {{ tab.label }}
          <span v-if="tab.alert" class="sr-only">needs attention</span>
        </span>
        <span v-if="tab.count" class="kit-count-place">
          <span class="kit-count">
            {{ countText(tab.count) }}
            <span class="sr-only">open</span>
          </span>
        </span>
        <span v-else-if="tab.alert" class="kit-alert-dot" aria-hidden="true" />
      </button>
    </div>
  </nav>
</template>
