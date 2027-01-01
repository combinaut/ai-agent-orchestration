<script setup lang="ts">
import KitLine from "#app/kit/KitLine.vue";
import MachineBar from "#app/machine/MachineBar.vue";
import { numberOf, textTone } from "#app/machine/words.ts";
import type { LimitBar } from "#app/types/LimitBar.ts";

defineProps<{
  title: string;
  value: string;
  bar: LimitBar | null;
  selected?: boolean;
  stale?: boolean;
}>();
const emit = defineEmits<{ pick: [] }>();
</script>

<template>
  <kit-line :title="title" tappable :selected="selected" :stale="stale" @pick="emit('pick')">
    <template #end>
      <span class="machine-number">{{ numberOf(value) }}</span>
    </template>
    <template #bar><machine-bar :bar="bar" /></template>
    <template v-if="$slots.default" #default>
      <span :class="bar ? textTone(bar.level) : undefined"><slot /></span>
    </template>
  </kit-line>
</template>
