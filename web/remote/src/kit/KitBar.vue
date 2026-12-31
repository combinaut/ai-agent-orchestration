<script setup lang="ts">
import KitIcon from "#app/kit/KitIcon.vue";

defineProps<{ backLabel?: string; scrolled: number }>();
const emit = defineEmits<{ back: [] }>();
</script>

<template>
  <header class="kit-bar" :style="{ '--scrolled': scrolled }">
    <div class="kit-bar-in">
      <button v-if="backLabel" type="button" class="kit-push-back kit-glass" @click="emit('back')">
        <kit-icon name="back" />
        <span class="sr-only">Back to {{ backLabel }}</span>
      </button>
      <slot />
    </div>
  </header>
</template>
