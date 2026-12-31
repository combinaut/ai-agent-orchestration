<script setup lang="ts">
import KitIcon from "#app/kit/KitIcon.vue";
import KitMark from "#app/kit/KitMark.vue";
import KitTime from "#app/kit/KitTime.vue";
import { barWordOf, type Pause } from "#app/live/pause.ts";
import { computed, onScopeDispose, ref, watch } from "vue";

const BACK_FOR_MS = 1_800;

const { pause, dataFrom } = defineProps<{ pause?: Pause; dataFrom?: number }>();
const word = computed(() => barWordOf(pause, dataFrom));
const isBack = ref(false);
let timer: ReturnType<typeof setTimeout> | undefined;

watch(word, (_, before) => {
  clearTimeout(timer);
  isBack.value = !pause && before === "offline";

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
    <template v-if="word === 'offline' && dataFrom !== undefined">
      <span class="sr-only">
        <template v-if="!pause?.reload">{{ pause?.text }}</template>
        Showing data from
        <kit-time :utc="dataFrom" />
        .
      </span>
      <span class="kit-bar-word" aria-hidden="true">
        <kit-icon name="cloud" />
        <span>
          Offline, as of
          <kit-time :utc="dataFrom" />
        </span>
      </span>
    </template>
    <span v-else-if="word && pause?.connecting" class="kit-bar-word">Connecting…</span>
    <template v-else-if="word">
      <span class="sr-only">{{ pause?.text }}</span>
      <span class="kit-bar-word" aria-hidden="true">Connecting…</span>
    </template>
    <template v-else-if="isBack">
      <kit-mark sign="okay" />
      Back online
    </template>
  </div>
</template>
