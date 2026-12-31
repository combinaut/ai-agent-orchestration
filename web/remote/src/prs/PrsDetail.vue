<script setup lang="ts">
import KitFact from "#app/kit/KitFact.vue";
import KitMark from "#app/kit/KitMark.vue";
import KitSource from "#app/kit/KitSource.vue";
import { updatedOf } from "#app/kit/source.ts";
import KitTime from "#app/kit/KitTime.vue";
import { gateText, isFresh, refOf, signFor, stateOf, subtitleOf } from "#app/prs/words.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import { computed } from "vue";

const { list, item, paused, inPush } = defineProps<{
  list: PrsSnapshot;
  item?: PrItem;
  paused?: boolean;
  inPush?: boolean;
}>();

const fresh = computed(() => isFresh(list, paused));
/** Old data takes the same lines as fresh data, so the page keeps its place. */
const gate = computed(() => {
  const text = item ? gateText(item.gate, true) : "";

  return fresh.value ? text : text.replaceAll("✓", "—");
});
const updated = computed(() => updatedOf(list));
</script>

<template>
  <kit-source name="PR data" :status="list.status" :failures="list.failures" />
  <p v-if="list.unreadable > 0" class="kit-banner" role="alert">
    {{ list.unreadable }} unreadable · excluded from the list
  </p>
  <div class="px-safe-4 pb-4">
    <h3
      v-if="item && inPush"
      class="mt-3 text-start text-[1.5rem] leading-tight font-bold tracking-tight wrap-anywhere"
    >
      {{ item.title }}
    </h3>
    <p v-if="item && !inPush" class="mt-1 flex items-center gap-2 wrap-anywhere">
      <kit-mark :sign="signFor(item, fresh)" />
      {{ subtitleOf(item) }}
    </p>
    <dl v-if="item" class="kit-facts @container" :class="{ 'kit-stale': !fresh }">
      <kit-fact label="Pull request">{{ refOf(item) }}</kit-fact>
      <kit-fact label="Status">
        <span class="inline-flex items-center gap-2">
          <kit-mark :sign="signFor(item, fresh)" />
          <span>{{ stateOf(item.state).label }}</span>
        </span>
      </kit-fact>
      <kit-fact v-if="item.owner" label="Owner">{{ item.owner }}</kit-fact>
      <kit-fact v-if="item.base" label="Base">{{ item.base }}</kit-fact>
      <kit-fact v-if="item.head_short" label="Head">{{ item.head_short }}</kit-fact>
      <kit-fact label="Gate">{{ gate }}</kit-fact>
      <kit-fact v-if="item.failures.length > 0" label="Failing">
        {{ item.failures.join(", ") }}
      </kit-fact>
      <kit-fact label="GitHub">
        <a
          class="kit-link -my-2 inline-flex min-h-11 items-center"
          :href="item.url"
          target="_blank"
          rel="noopener noreferrer"
        >
          Open on GitHub
        </a>
      </kit-fact>
      <kit-fact v-if="updated !== undefined" label="Updated">
        <kit-time :utc="updated" />
      </kit-fact>
    </dl>
    <p class="kit-soft mt-3 px-2 text-sm">CI and the sweep are checked again at the merge.</p>
  </div>
</template>
