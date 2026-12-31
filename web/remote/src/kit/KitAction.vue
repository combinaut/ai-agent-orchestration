<script setup lang="ts">
import { kButton } from "konsta/vue";

/** A button with the text of its last failure beside it. */
defineProps<{ label: string; busy: boolean; error: string; submit?: boolean; quiet?: boolean }>();
const emit = defineEmits<{ run: [] }>();
</script>

<template>
  <div>
    <k-button
      :type="submit ? 'submit' : 'button'"
      :disabled="busy"
      :outline="quiet"
      large
      rounded
      class="h-auto! min-h-12"
      @click="emit('run')"
    >
      {{ label }}
    </k-button>
    <p role="status" class="kit-error">{{ error }}</p>
  </div>
</template>
