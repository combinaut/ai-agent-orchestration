<script setup lang="ts">
import KitFact from "#app/kit/KitFact.vue";
import KitSource from "#app/kit/KitSource.vue";
import { isStale, updatedOf } from "#app/kit/source.ts";
import KitMark from "#app/kit/KitMark.vue";
import KitTime from "#app/kit/KitTime.vue";
import MachineBar from "#app/machine/MachineBar.vue";
import {
  type MachineItem,
  activeRunsText,
  WATCHER_SIGNS,
  watcherDot,
  watcherText,
} from "#app/machine/words.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import { computed } from "vue";

const { list, item, paused } = defineProps<{
  list: MachineSnapshot;
  item?: MachineItem;
  paused?: boolean;
}>();

const stale = computed(() => paused || isStale(list));
const updated = computed(() => updatedOf(list));
const runs = computed(() => activeRunsText(list));
const dot = computed(() => watcherDot(list.watchers, stale.value));
</script>

<template>
  <kit-source name="Machine data" :status="list.status" :failures="list.failures" />
  <div class="px-safe-4 pb-2">
    <dl v-if="item" class="kit-facts @container" :class="{ 'kit-stale': stale }">
      <template v-if="item.kind === 'usage'">
        <kit-fact label="Provider">{{ item.row.provider }}</kit-fact>
        <kit-fact label="Window">{{ item.row.window_label }}</kit-fact>
        <kit-fact label="Usage">
          <span>{{ item.row.value_text }}</span>
          <machine-bar :bar="item.row.bar" />
        </kit-fact>
        <kit-fact label="Pace">{{ item.row.pace_text }}</kit-fact>
        <kit-fact v-if="item.row.reset_utc !== null" label="Resets">
          <kit-time :utc="item.row.reset_utc" />
        </kit-fact>
        <kit-fact v-if="item.row.avoided_until_utc !== null" label="Avoiding until">
          <kit-time :utc="item.row.avoided_until_utc" />
        </kit-fact>
      </template>
      <template v-else-if="item.kind === 'host'">
        <kit-fact label="Reading">
          <span>{{ item.metric.value_text }}</span>
          <machine-bar :bar="item.metric.bar" />
        </kit-fact>
        <kit-fact v-if="item.metric.detail_text" label="Detail">
          {{ item.metric.detail_text }}
        </kit-fact>
        <kit-fact v-if="runs" label="Active runs">{{ runs }}</kit-fact>
      </template>
      <template v-else>
        <kit-fact label="Watchers">
          <span class="inline-flex items-center gap-2">
            <kit-mark v-if="dot" :sign="WATCHER_SIGNS[dot]" />
            <span>{{ watcherText(item.watchers, stale) }}</span>
          </span>
        </kit-fact>
        <kit-fact v-if="item.watchers.kind === 'Stale'" label="Action">
          Run orch doctor on the Mac.
        </kit-fact>
      </template>
      <kit-fact v-if="updated !== undefined" label="Data from">
        <kit-time :utc="updated" />
      </kit-fact>
    </dl>
    <p class="kit-soft mt-3 px-2 text-sm">
      Read-only view. Run orch doctor on the Mac to inspect or repair.
    </p>
  </div>
</template>
