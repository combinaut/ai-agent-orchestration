<script setup lang="ts">
import KitMark from "#app/kit/KitMark.vue";
import { gatesOf } from "#app/prs/words.ts";
import { macText } from "#app/todo/words.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";

/** What the Mac asks, to read only. */
defineProps<{ item: TodoItem; pr?: PrItem }>();
</script>

<template>
  <ol v-if="item.kind.kind === 'Question' && item.kind.data.choices.length" class="todo-choices">
    <li v-for="(choice, index) in item.kind.data.choices" :key="index">{{ choice }}</li>
  </ol>
  <ul v-if="pr && gatesOf(pr).length" class="todo-gates">
    <li v-for="gate in gatesOf(pr)" :key="gate">
      <kit-mark sign="okay" />
      {{ gate }}
    </li>
  </ul>
  <p class="todo-mac">{{ macText(item) }}</p>
</template>
