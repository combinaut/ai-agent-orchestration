<script setup lang="ts">
import { bandOf, isWorking, rowsOf, taskOf } from "#app/agents/words.ts";
import KitMark from "#app/kit/KitMark.vue";
import KitRow from "#app/kit/KitRow.vue";
import KitWork from "#app/kit/KitWork.vue";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import { kList } from "konsta/vue";
import { computed } from "vue";

/** Nothing is open: who works right now. */
const { agents } = defineProps<{ agents?: AgentsSnapshot }>();
const emit = defineEmits<{ agent: [id: string] }>();

const working = computed(() =>
  agents?.status.kind === "Live" ? rowsOf(agents).filter(isWorking) : [],
);
</script>

<template>
  <div class="todo-calm">
    <kit-mark sign="okay" />
    <h2>All answered</h2>
    <p>
      Nothing needs you right now.
      <template v-if="working.length > 0">This is what your agents do.</template>
    </p>
  </div>
  <k-list v-if="working.length > 0" strong inset>
    <kit-row
      v-for="agent in working"
      :key="agent.id"
      :title="agent.name"
      :text="taskOf(agent) ?? ''"
      @pick="emit('agent', agent.id)"
    >
      <template #media><kit-work :band="bandOf(agent)" /></template>
    </kit-row>
  </k-list>
</template>
