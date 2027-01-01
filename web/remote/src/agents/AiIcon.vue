<script setup lang="ts">
import { familyOf } from "#app/agents/words.ts";
import type { AiFamily } from "#app/types/AiFamily.ts";
import { computed } from "vue";

const { family } = defineProps<{ family: AiFamily }>();
const info = computed(() => familyOf(family));
</script>

<template>
  <svg class="agent-ai-icon" :class="info.tone" viewBox="0 0 16 16" aria-hidden="true">
    <path v-if="info.shape === 'claude'" d="M8 1v14M1 8h14M3 3l10 10M13 3L3 13" />
    <path v-else-if="info.shape === 'codex'" d="M8 1.5l5.6 3.25v6.5L8 14.5l-5.6-3.25v-6.5z" />
    <path
      v-else-if="info.shape === 'gemini'"
      fill="currentColor"
      d="M8 1q1 6 7 7-6 1-7 7-1-6-7-7 6-1 7-7z"
    />
    <circle v-else-if="info.shape === 'pi'" cx="8" cy="8" r="5.5" />
    <circle v-else cx="8" cy="8" r="4" />
  </svg>
</template>
