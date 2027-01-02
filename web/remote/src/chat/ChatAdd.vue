<script setup lang="ts">
import KitIcon from "#app/kit/KitIcon.vue";
import { ref, useTemplateRef, onBeforeUnmount, onMounted } from "vue";

const emit = defineEmits<{ pick: [files: FileList] }>();
const open = ref(false);
const root = useTemplateRef("root");
const choices = ["Camera", "Photos", "Files"] as const;

function outside(event: Event) {
  if (root.value && !event.composedPath().includes(root.value)) {
    open.value = false;
  }
}
onMounted(() => document.addEventListener("pointerdown", outside, true));
onBeforeUnmount(() => document.removeEventListener("pointerdown", outside, true));

function choose(event: MouseEvent) {
  open.value = false;
  const button = event.currentTarget as HTMLButtonElement;
  button.parentElement?.querySelector("input")?.click();
}
function picked(event: Event) {
  const input = event.target as HTMLInputElement;
  if (input.files?.length) {
    emit("pick", input.files);
  }
  input.value = "";
}
</script>

<template>
  <div ref="root" class="relative" @keydown.esc="open = false">
    <button
      type="button"
      class="grid place-items-center"
      aria-label="Add attachment"
      :aria-expanded="open"
      @click="open = !open"
    >
      <kit-icon name="plus" />
    </button>
    <div v-show="open" class="chat-pickers">
      <div v-for="name of choices" :key="name">
        <button type="button" @click="choose">
          <kit-icon :name="name" />
          {{ name }}
        </button>
        <input
          hidden
          type="file"
          :accept="name === 'Files' ? undefined : 'image/*,video/*'"
          :capture="name === 'Camera' ? 'environment' : undefined"
          :multiple="name !== 'Camera'"
          @change="picked"
        />
      </div>
    </div>
  </div>
</template>
