<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitList from "#app/kit/KitList.vue";
import KitSource from "#app/kit/KitSource.vue";
import { isStale } from "#app/kit/source.ts";
import { atLastUpdate } from "#app/kit/time.ts";
import KitTime from "#app/kit/KitTime.vue";
import MachineBar from "#app/machine/MachineBar.vue";
import { activeRunsText, watcherDot, watcherText } from "#app/machine/words.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import { kBlock, kBlockTitle, kListItem } from "konsta/vue";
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
const summaryPrefix = computed(() => (list.failures.length > 0 ? "Partial data · " : "Updated "));
</script>

<template>
  <p v-if="list.status.kind === 'Live'" class="kit-soft pt-2 px-safe-4 text-sm" aria-live="polite">
    {{ summaryPrefix }}
    <kit-time :utc="list.captured_utc" />
  </p>
  <kit-source name="Machine data" :status="list.status" :failures="list.failures" />
  <kit-empty
    v-if="unavailable"
    title="Machine data unavailable"
    text="Check the Mac or refresh in a moment."
  />
  <template v-else>
    <kit-list v-if="list.usage.length > 0" title="AI usage">
      <k-list-item
        v-for="row in list.usage"
        :key="row.id"
        link
        link-component="button"
        :link-props="{
          type: 'button',
          'aria-current': selected === `usage:${row.id}` ? 'true' : undefined,
        }"
        class="kit-row"
        :class="{ 'kit-stale': stale }"
        :title="`${row.provider} · ${row.window_label}`"
        :subtitle="row.value_text"
        title-wrap-class="items-start!"
        title-font-size-ios="text-[1.0625rem]"
        title-font-size-material="text-base"
        @click="emit('pick', `usage:${row.id}`)"
      >
        <template #footer>
          <machine-bar :bar="row.bar" />
          <span class="block text-sm">
            {{ row.pace_text }}
            <template v-if="row.reset_utc !== null">
              · Resets
              <kit-time :utc="row.reset_utc" />
            </template>
            <template v-if="row.avoided_until_utc !== null">
              · Avoiding until
              <kit-time :utc="row.avoided_until_utc" />
            </template>
          </span>
        </template>
      </k-list-item>
    </kit-list>
    <template v-else>
      <k-block-title component="h2">AI usage</k-block-title>
      <k-block strong inset>
        <p class="kit-soft">{{ noUsage }}</p>
      </k-block>
    </template>

    <kit-list v-if="list.host.length > 0" title="This Mac">
      <k-list-item
        v-for="metric in list.host"
        :key="metric.id"
        link
        link-component="button"
        :link-props="{
          type: 'button',
          'aria-current': selected === `host:${metric.id}` ? 'true' : undefined,
        }"
        class="kit-row"
        :class="{ 'kit-stale': stale }"
        :title="metric.label"
        :subtitle="metric.value_text"
        title-wrap-class="items-start!"
        title-font-size-ios="text-[1.0625rem]"
        title-font-size-material="text-base"
        @click="emit('pick', `host:${metric.id}`)"
      >
        <template #footer>
          <machine-bar :bar="metric.bar" />
          <span v-if="metric.detail_text" class="block text-sm">{{ metric.detail_text }}</span>
        </template>
      </k-list-item>
    </kit-list>
    <p v-if="runs" class="kit-soft px-safe-4 pb-2 text-sm wrap-anywhere">Running: {{ runs }}</p>

    <kit-list title="Background watchers">
      <k-list-item
        link
        link-component="button"
        :link-props="{
          type: 'button',
          'aria-current': selected === 'watchers' ? 'true' : undefined,
        }"
        class="kit-row"
        :class="{ 'kit-stale': stale }"
        :title="watcherText(list.watchers, stale)"
        :subtitle="list.watchers.kind === 'Stale' ? 'Run orch doctor on the Mac.' : undefined"
        title-wrap-class="items-start!"
        title-font-size-ios="text-[1.0625rem]"
        title-font-size-material="text-base"
        @click="emit('pick', 'watchers')"
      >
        <template v-if="dot" #media>
          <span class="machine-dot" :class="`machine-dot-${dot}`" aria-hidden="true" />
        </template>
      </k-list-item>
    </kit-list>

    <p v-if="list.omitted > 0" class="kit-soft px-safe-4 pb-4 text-sm">
      +{{ list.omitted }} more readings not shown
    </p>
  </template>
</template>
