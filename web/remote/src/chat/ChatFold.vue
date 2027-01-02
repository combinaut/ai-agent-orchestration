<script setup lang="ts">
import { useId } from "vue";

/** A quiet line that opens what is behind it. */
defineProps<{
  /** The first item behind the line. */
  item?: string;
  open: boolean;
}>();
const emit = defineEmits<{ fold: [] }>();
defineSlots<{ line: () => unknown; default: () => unknown }>();
const id = useId();
</script>

<template>
  <div class="chat-steps">
    <button
      type="button"
      class="chat-fold"
      :aria-expanded="open"
      :aria-controls="open ? id : undefined"
      :data-item="item"
      data-fold
      @click="emit('fold')"
    >
      <slot name="line" />
    </button>
    <div v-if="open" :id="id"><slot /></div>
  </div>
</template>
