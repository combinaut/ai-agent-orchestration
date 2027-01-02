<script setup lang="ts">
import KitIcon from "#app/kit/KitIcon.vue";
import { machineProblem, machineSummary, safetyProblem, safetySummary } from "#app/more/words.ts";
import type { SafetyLoad } from "#app/safety/words.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import { kList, kListItem } from "konsta/vue";
import { computed } from "vue";

const { machine, machinePaused, safety, safetyPaused, version } = defineProps<{
  version?: string;
  machine?: MachineSnapshot;
  machinePaused: boolean;
  safety: SafetyLoad;
  safetyPaused: boolean;
}>();
const emit = defineEmits<{ pick: [screen: "machine" | "safety"] }>();

const machineAlert = computed(() => machineProblem(machine, machinePaused));
const safetyAlert = computed(() => safetyProblem(safety, safetyPaused));
const items = computed(
  () =>
    [
      {
        name: "machine" as const,
        title: "Machine",
        subtitle: machineSummary(machine, machinePaused),
        icon: "machine" as const,
        alert: machineAlert.value,
      },
      {
        name: "safety" as const,
        title: "Safety",
        subtitle: safetySummary(safety, safetyPaused),
        icon: "safety" as const,
        alert: safetyAlert.value,
      },
    ] as const,
);
</script>

<template>
  <k-list strong inset>
    <k-list-item
      v-for="item in items"
      :key="item.name"
      link
      link-component="button"
      :link-props="{ type: 'button' }"
      class="kit-row"
      :title="item.title"
      title-wrap-class="items-center!"
      title-font-size-ios="text-[1.0625rem]"
      title-font-size-material="text-base"
      @click="emit('pick', item.name)"
    >
      <template #subtitle>
        <span class="text-[0.89rem]" :class="item.alert ? 'kit-warn-text' : 'kit-soft'">
          {{ item.subtitle }}
        </span>
      </template>
      <template #media>
        <span class="kit-more-badge" aria-hidden="true">
          <kit-icon :name="item.icon" />
        </span>
      </template>
    </k-list-item>
  </k-list>
  <p v-if="version" class="kit-soft px-4 text-center text-sm">{{ version }} on your Mac</p>
</template>
