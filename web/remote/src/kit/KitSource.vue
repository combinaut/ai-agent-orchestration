<script setup lang="ts">
import KitTime from "#app/kit/KitTime.vue";
import type { PrsStatus } from "#app/types/PrsStatus.ts";

/** The four states of a source. `failures` names single parts that cannot be read. */
defineProps<{
  name: string;
  status: PrsStatus;
  setup?: string;
  failures?: readonly [string, number][];
}>();
</script>

<template>
  <p v-if="status.kind === 'Stale'" class="kit-banner" role="alert">
    {{ name }} unreachable — last updated
    <kit-time :utc="status.data.last_ok_utc" />
  </p>
  <p v-else-if="status.kind === 'Unavailable'" class="kit-banner" role="alert">
    {{ name }} unavailable since
    <kit-time :utc="status.data.since_utc" />
  </p>
  <p v-else-if="status.kind === 'Unconfigured'" class="kit-banner">
    {{ name }} is not set up. {{ setup }}
  </p>
  <p v-for="[part, since] in failures" :key="part" class="kit-banner" role="alert">
    {{ part }} unavailable since
    <kit-time :utc="since" />
  </p>
</template>
