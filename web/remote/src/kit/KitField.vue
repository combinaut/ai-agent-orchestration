<script setup lang="ts">
defineProps<{ label: string; maxlength: number }>();
const text = defineModel<string>({ required: true });
</script>

<template>
  <label class="block">
    <span class="kit-soft">{{ label }}</span>
    <input
      v-model="text"
      class="kit-field"
      autocomplete="off"
      autocapitalize="characters"
      spellcheck="false"
      :maxlength="maxlength"
    />
  </label>
</template>
