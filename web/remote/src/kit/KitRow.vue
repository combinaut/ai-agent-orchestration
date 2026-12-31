<script setup lang="ts">
import KitMark from "#app/kit/KitMark.vue";
import type { Sign } from "#app/kit/marks.ts";
import { kListItem } from "konsta/vue";

defineProps<{
  title: string;
  text: string;
  after?: string;
  sign: Sign;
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
    <template #media><kit-mark :sign="sign" /></template>
    <template v-if="$slots.default" #footer><slot /></template>
  </k-list-item>
</template>
