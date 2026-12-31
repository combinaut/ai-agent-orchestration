<script setup lang="ts">
import { kListItem } from "konsta/vue";

/** A row with its value at the end, and room for a bar and small words below. */
defineProps<{
  title: string;
  /** A row without it is text only. */
  tappable?: boolean;
  selected?: boolean;
  stale?: boolean;
}>();
const emit = defineEmits<{ pick: [] }>();
</script>

<template>
  <k-list-item
    :link="tappable"
    :link-component="tappable ? 'button' : 'a'"
    :link-props="
      tappable ? { type: 'button', 'aria-current': selected ? 'true' : undefined } : undefined
    "
    :class="[{ 'kit-stale': stale }, tappable ? 'kit-row kit-line-row' : '']"
    @click="tappable && emit('pick')"
  >
    <template #inner>
      <span class="kit-line">
        <span class="min-w-0 flex-1">{{ title }}</span>
        <span v-if="$slots.end" class="kit-line-end"><slot name="end" /></span>
      </span>
      <slot name="bar" />
      <span v-if="$slots.default" class="kit-line-text"><slot /></span>
    </template>
  </k-list-item>
</template>
