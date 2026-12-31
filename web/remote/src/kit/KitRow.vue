<script setup lang="ts">
import { kListItem } from "konsta/vue";

/** `band` is the colour number that the orch sidebar uses. */
defineProps<{
  title: string;
  text: string;
  after?: string;
  band: number;
  selected?: boolean;
  stale?: boolean;
}>();
const emit = defineEmits<{ pick: [] }>();
</script>

<template>
  <k-list-item
    link
    link-component="button"
    :link-props="{ type: 'button', 'aria-current': selected ? 'true' : undefined }"
    class="kit-row"
    :class="{ 'kit-stale': stale }"
    :title="title"
    :text="text"
    :after="after"
    title-wrap-class="items-start!"
    title-font-size-ios="text-[1.0625rem]"
    title-font-size-material="text-base"
    @click="emit('pick')"
  >
    <template #media><span class="kit-dot" :class="`band-${band}`" /></template>
    <template v-if="$slots.default" #footer><slot /></template>
  </k-list-item>
</template>
