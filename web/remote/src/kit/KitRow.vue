<script setup lang="ts">
import KitMark from "#app/kit/KitMark.vue";
import type { Sign } from "#app/kit/marks.ts";
import { kListItem } from "konsta/vue";

defineProps<{
  title: string;
  text?: string;
  after?: string;
  sign?: Sign;
  selected?: boolean;
  stale?: boolean;
  disabled?: boolean;
}>();
const emit = defineEmits<{ pick: [] }>();
</script>

<template>
  <k-list-item
    link
    link-component="button"
    :link-props="{
      type: 'button',
      disabled: disabled || undefined,
      'aria-current': selected ? 'true' : undefined,
    }"
    class="kit-row"
    :class="{ 'kit-stale': stale }"
    :text="text"
    :after="after"
    title-wrap-class="items-start!"
    title-font-size-ios="text-[1.0625rem]"
    title-font-size-material="text-base"
    @click="emit('pick')"
  >
    <template v-if="sign || $slots.media" #media>
      <slot name="media"><kit-mark v-if="sign" :sign="sign" /></slot>
    </template>
    <template #title>
      <span class="line-clamp-2">{{ title }}</span>
    </template>
    <template v-if="$slots.text" #text><slot name="text" /></template>
  </k-list-item>
</template>
