<script setup lang="ts" generic="Name extends string">
import KitIcon from "#app/kit/KitIcon.vue";
import type { IconName } from "#app/kit/icons.ts";
import { kTabbar, kTabbarLink, kToolbarPane } from "konsta/vue";

export interface Tab<Of extends string> {
  name: Of;
  label: string;
  icon: IconName;
  count?: number;
  alert?: boolean;
}

defineProps<{ tabs: readonly Tab<Name>[]; active: Name }>();
const emit = defineEmits<{ pick: [name: Name] }>();

const COLORS = { textActiveIos: "text-[#0065d4] dark:text-[#409cff]" };

const countText = (count: number) => (count > 99 ? "99+" : String(count));
</script>

<template>
  <k-tabbar
    labels
    icons
    component="nav"
    aria-label="Screens"
    class="kit-tabs flex-none"
    inner-class="md:w-full"
  >
    <k-toolbar-pane class="w-full! min-w-0">
      <k-tabbar-link
        v-for="tab in tabs"
        :key="tab.name"
        component="button"
        :colors="COLORS"
        :active="tab.name === active"
        :link-props="{ type: 'button', 'aria-current': tab.name === active ? 'page' : undefined }"
        @click="emit('pick', tab.name)"
      >
        <template #icon>
          <span class="relative">
            <kit-icon :name="tab.icon" />
            <span v-if="tab.count" class="kit-count">
              {{ countText(tab.count) }}
              <span class="sr-only">open</span>
            </span>
            <span v-else-if="tab.alert" class="kit-alert-dot" aria-hidden="true" />
          </span>
        </template>
        <template #label>
          {{ tab.label }}
          <span v-if="tab.alert" class="sr-only">needs attention</span>
        </template>
      </k-tabbar-link>
    </k-toolbar-pane>
  </k-tabbar>
</template>
