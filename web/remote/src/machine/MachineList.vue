<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitLine from "#app/kit/KitLine.vue";
import KitList from "#app/kit/KitList.vue";
import KitMark from "#app/kit/KitMark.vue";
import KitSource from "#app/kit/KitSource.vue";
import { isStale } from "#app/kit/source.ts";
import { atLastUpdate } from "#app/kit/time.ts";
import KitTime from "#app/kit/KitTime.vue";
import MachineMeter from "#app/machine/MachineMeter.vue";
import {
  activeRunsText,
  notesOf,
  WATCHER_SIGNS,
  watcherDot,
  watcherText,
} from "#app/machine/words.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import { kBlock, kBlockTitle } from "konsta/vue";
import { computed } from "vue";

const { list, paused } = defineProps<{
  list: MachineSnapshot;
  selected?: string;
  paused: boolean;
}>();
const emit = defineEmits<{ pick: [id: string] }>();

const stale = computed(() => paused || isStale(list));
const unavailable = computed(() => list.status.kind === "Unavailable");
const noUsage = computed(() =>
  paused ? atLastUpdate("No providers enabled", list.captured_utc) : "No providers enabled.",
);
const runs = computed(() => activeRunsText(list));
const dot = computed(() => watcherDot(list.watchers, stale.value));
</script>

<template>
  <p v-if="list.status.kind === 'Live' && list.failures.length > 0" class="kit-screen-sub">
    Partial data
  </p>
  <kit-source name="Machine data" :status="list.status" :failures="list.failures" />
  <kit-empty
    v-if="unavailable"
    title="Machine data unavailable"
    text="Check the Mac or refresh in a moment."
  />
  <template v-else>
    <kit-list v-if="list.usage.length > 0" title="AI use">
      <machine-meter
        v-for="row in list.usage"
        :key="row.id"
        :title="`${row.provider} · ${row.window_label}`"
        :value="row.value_text"
        :bar="row.bar"
        :selected="selected === `usage:${row.id}`"
        :stale="stale"
        @pick="emit('pick', `usage:${row.id}`)"
      >
        {{ row.pace_text }}
        <template v-if="row.reset_utc !== null">
          · Resets
          <kit-time :utc="row.reset_utc" />
        </template>
        <template v-if="row.avoided_until_utc !== null">
          · Avoiding until
          <kit-time :utc="row.avoided_until_utc" />
        </template>
      </machine-meter>
    </kit-list>
    <template v-else>
      <k-block-title component="h2">AI use</k-block-title>
      <k-block strong inset>
        <p class="kit-soft">{{ noUsage }}</p>
      </k-block>
    </template>

    <kit-list title="This Mac">
      <machine-meter
        v-for="metric in list.host"
        :key="metric.id"
        :title="metric.label"
        :value="metric.value_text"
        :bar="metric.bar"
        :selected="selected === `host:${metric.id}`"
        :stale="stale"
        @pick="emit('pick', `host:${metric.id}`)"
      >
        <template v-if="notesOf(metric)" #default>{{ notesOf(metric) }}</template>
      </machine-meter>
      <kit-line v-if="runs" title="Heavy jobs" :stale="stale">{{ runs }}</kit-line>
      <kit-line
        title="Background watchers"
        tappable
        :selected="selected === 'watchers'"
        :stale="stale"
        @pick="emit('pick', 'watchers')"
      >
        <template v-if="dot" #end><kit-mark :sign="WATCHER_SIGNS[dot]" /></template>
        {{ watcherText(list.watchers, stale) }}
        <template v-if="list.watchers.kind === 'Stale'">· Run orch doctor on the Mac.</template>
      </kit-line>
    </kit-list>

    <p v-if="list.omitted > 0" class="kit-footnote">+{{ list.omitted }} more readings not shown</p>
    <p v-if="list.status.kind === 'Live'" class="kit-footnote" aria-live="polite">
      Updated
      <kit-time :utc="list.captured_utc" />
    </p>
  </template>
</template>
