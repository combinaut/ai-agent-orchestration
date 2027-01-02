<script setup lang="ts">
import { photoEdge, photos } from "#app/chat/photos.ts";
import { useTemplateRef, watchEffect } from "vue";
const { id } = defineProps<{ id: string }>();
const canvas = useTemplateRef("canvas");
watchEffect(() => {
  const source = photos.get(id);
  if (source) {
    canvas.value?.getContext("2d")?.drawImage(source, 0, 0);
  }
});
</script>
<template>
  <canvas
    v-if="photos.has(id)"
    ref="canvas"
    :width="photoEdge"
    :height="photoEdge"
    aria-hidden="true"
  />
</template>
