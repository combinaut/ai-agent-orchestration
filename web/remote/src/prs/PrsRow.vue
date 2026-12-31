<script setup lang="ts">
import KitIcon from "#app/kit/KitIcon.vue";
import KitMark from "#app/kit/KitMark.vue";
import { signFor, statusOf } from "#app/prs/words.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import { kListItem } from "konsta/vue";

defineProps<{
  item: PrItem;
  band?: number;
  fresh: boolean;
  withRepo?: boolean;
  selected?: boolean;
}>();
const emit = defineEmits<{ pick: [] }>();
</script>

<template>
  <k-list-item
    link
    link-component="button"
    :link-props="{ type: 'button', 'aria-current': selected ? 'true' : undefined }"
    class="kit-row prs-item"
    :class="{ 'kit-stale': !fresh }"
    @click="emit('pick')"
  >
    <template #media><kit-mark :sign="signFor(item, fresh)" /></template>
    <template #inner>
      <span class="prs-row">
        <span class="min-w-0 flex-1">
          <span class="prs-title">{{ item.title }}</span>
          <span class="prs-text">
            <span :class="`prs-${signFor(item, fresh)}`">{{ statusOf(item) }}</span>
            <template v-if="withRepo">· {{ item.repo }}</template>
          </span>
        </span>
        <span class="prs-end">
          <span v-if="band !== undefined" class="kit-dot" :class="`band-${band}`" />
          {{ item.number }}
          <kit-icon name="go" class="prs-go" />
        </span>
      </span>
    </template>
  </k-list-item>
</template>
