<script setup lang="ts">
import KitTime from "#app/kit/KitTime.vue";
import type { Pause } from "#app/live/pause.ts";
import { useKeepPlace } from "#app/live/useKeepPlace.ts";
import { useTemplateRef } from "vue";

defineProps<{ pause: Pause; dataFrom?: number }>();
const banner = useTemplateRef<HTMLElement>("banner");
useKeepPlace(banner);
const reload = () => location.reload();
</script>

<template>
  <div ref="banner" :class="pause.reload ? 'kit-banner' : 'kit-note'" role="status">
    {{ pause.text }}
    <template v-if="dataFrom !== undefined && !pause.reload">
      Showing data from
      <kit-time :utc="dataFrom" />
      .
    </template>
    <button v-if="pause.reload" type="button" class="kit-link min-h-11 min-w-11" @click="reload">
      Reload
    </button>
  </div>
</template>
