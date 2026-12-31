<script setup lang="ts">
import KitIcon from "#app/kit/KitIcon.vue";
import KitMark from "#app/kit/KitMark.vue";
import KitTime from "#app/kit/KitTime.vue";
import type { Pause } from "#app/live/Live.ts";
import { isOffline } from "#app/live/offline.ts";
import { computed, onScopeDispose, ref, watch } from "vue";

/** The stream is renewed often; kit.css shows a pause after the same wait. */
const SHOWN_AFTER_MS = 800;
const BACK_FOR_MS = 1_800;

const { pause, dataFrom } = defineProps<{ pause?: Pause; dataFrom?: number }>();
const offline = computed(() => isOffline(pause, dataFrom));
const isBack = ref(false);
let since = performance.now();
let timer: ReturnType<typeof setTimeout> | undefined;

watch(offline, (isOff) => {
  clearTimeout(timer);
  const lasted = performance.now() - since;
  since = performance.now();
  isBack.value = !isOff && !pause && lasted > SHOWN_AFTER_MS;

  if (isBack.value) {
    timer = setTimeout(() => {
      isBack.value = false;
    }, BACK_FOR_MS);
  }
});
onScopeDispose(() => clearTimeout(timer));
</script>

<template>
  <div class="kit-bar-state" role="status">
    <template v-if="offline && dataFrom">
      <span class="sr-only">
        <template v-if="!pause?.reload">{{ pause?.text }}</template>
        Showing data from
        <kit-time :utc="dataFrom" />
        .
      </span>
      <span class="kit-bar-offline" aria-hidden="true">
        <kit-icon name="cloud" />
        <span>
          Offline, as of
          <kit-time :utc="dataFrom" />
        </span>
      </span>
    </template>
    <template v-else-if="isBack">
      <kit-mark sign="okay" />
      Back online
    </template>
  </div>
</template>
