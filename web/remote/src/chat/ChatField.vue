<script setup lang="ts">
/** The place to write in. It grows with its words. */
defineProps<{
  label: string;
  describedBy: string;
  /** Only the room of the words stays. */
  away?: boolean;
}>();
const text = defineModel<string>({ required: true });
const emit = defineEmits<{ send: []; left: [] }>();

/** Takes the words of an open composition too. */
function onInput({ currentTarget }: Event) {
  text.value = (currentTarget as HTMLTextAreaElement).value;
}

function onKey(event: KeyboardEvent) {
  if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && !event.isComposing) {
    event.preventDefault();
    emit("send");
  }
}
</script>

<template>
  <div class="chat-say-field">
    <!-- The copy of the words gives the field its height. -->
    <span class="chat-say-copy" aria-hidden="true">{{ `${text}\u200B` }}</span>
    <textarea
      v-if="!away"
      :value="text"
      rows="1"
      placeholder="Message…"
      :aria-label="label"
      :aria-describedby="describedBy"
      @input="onInput"
      @keydown="onKey"
      @blur="emit('left')"
    />
  </div>
</template>
