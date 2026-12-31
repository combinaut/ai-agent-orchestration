<script setup lang="ts">
import KitFact from "#app/kit/KitFact.vue";
import KitSource from "#app/kit/KitSource.vue";
import { updatedOf } from "#app/kit/source.ts";
import KitTime from "#app/kit/KitTime.vue";
import { bandOf, isStale, labelOf, stuckBand, stuckText } from "#app/todo/words.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { computed } from "vue";

const { list, paused } = defineProps<{ list: TodoSnapshot; item?: TodoItem; paused?: boolean }>();

const stale = computed(() => paused || isStale(list));
const updated = computed(() => updatedOf(list));
</script>

<template>
  <kit-source name="To-do data" :status="list.status" :failures="list.failures" />
  <div class="px-safe-4 pb-2">
    <p v-if="item" class="mt-0.5 flex items-center gap-2 px-1 text-[15px]">
      <span class="kit-dot" :class="`band-${stale ? 14 : bandOf(item)}`" />
      {{ labelOf(item) }}
    </p>
    <dl v-if="item" class="kit-facts @container" :class="{ 'kit-stale': stale }">
      <kit-fact label="Owner">{{ item.owner }}</kit-fact>
      <kit-fact v-if="item.age" label="Waiting">{{ item.age }}</kit-fact>
      <kit-fact v-if="item.reminder_due" label="Reminder">Due</kit-fact>
      <kit-fact v-if="item.kind.kind === 'Merge'" label="GitHub">
        <a
          class="kit-link -my-2 inline-flex min-h-11 items-center"
          :href="item.kind.data.pr_url"
          target="_blank"
          rel="noopener noreferrer"
        >
          Open {{ item.kind.data.pr_label }}
        </a>
      </kit-fact>
      <template v-else-if="item.kind.kind === 'Question'">
        <kit-fact v-if="item.kind.data.choices.length > 0" label="Choices">
          <ol class="list-decimal space-y-1 pl-5">
            <li v-for="(choice, index) in item.kind.data.choices" :key="index">{{ choice }}</li>
          </ol>
        </kit-fact>
        <kit-fact v-if="item.kind.data.in_pane" label="Where">Answer in pane on Mac</kit-fact>
        <kit-fact v-if="item.kind.data.queued" label="Status">Answer queued on Mac</kit-fact>
      </template>
      <kit-fact v-else label="State">
        <span class="inline-flex items-center gap-2">
          <span
            class="kit-dot"
            :class="`band-${stale ? 14 : stuckBand(item.kind.data.reason)}`"
            aria-hidden="true"
          />
          <span>{{ stuckText(item.kind.data.reason, item.kind.data.minutes) }}</span>
        </span>
      </kit-fact>
      <kit-fact v-if="updated !== undefined" label="Updated">
        <kit-time :utc="updated" />
      </kit-fact>
    </dl>
    <p class="kit-soft mt-3 px-2 text-sm">
      Read-only view. Answer questions or approve merges on the Mac.
    </p>
  </div>
</template>
