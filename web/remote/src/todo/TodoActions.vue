<script setup lang="ts">
import type { Todo } from "#app/todo/Todo.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import { usePressGuard } from "#app/todo/usePressGuard.ts";
import { computed } from "vue";

const props = defineProps<{
  item: TodoItem;
  todo?: Todo;
  stale?: boolean;
  inSheet?: boolean;
}>();

const editor = computed(() => props.todo?.editor(props.item));
const draft = computed(() => editor.value?.draft ?? "");
const writing = computed(() =>
  choices.value.length
    ? props.inSheet && editor.value?.writing
    : props.inSheet || editor.value?.writing,
);
const guarding = usePressGuard();
const pending = computed(() => props.todo?.pendingOf(props.item.id));
const fail = computed(() => props.todo?.errorOf(props.item.id));
const busy = computed(() => Boolean(props.stale || pending.value));
const off = computed(() => busy.value || guarding.value);
const choices = computed(() => props.item.answer?.choices ?? []);
const onInput = (e: Event) => {
  editor.value?.input((e.target as HTMLTextAreaElement).value);
};

function fallback({ kind, text_on_mac }: TodoItem): string {
  if (kind.kind === "Stuck") {
    return "Check on your Mac.";
  }

  if (kind.kind === "Question" && kind.data.in_pane) {
    return "Answer in pane on your Mac.";
  }

  return text_on_mac ? "Too long for this device. Answer on your Mac." : "Answer on your Mac.";
}
</script>

<template>
  <template v-if="item.answer">
    <p v-if="item.kind.kind === 'Merge'" class="todo-pr">{{ item.kind.data.pr_label }}</p>
    <div v-if="choices.length" class="todo-btns">
      <button
        v-for="(choice, i) in choices"
        :key="`${i}-${guarding}`"
        type="button"
        class="todo-btn"
        :class="{ 'todo-btn-pick': i + 1 === item.answer.pick }"
        :disabled="off"
        :aria-busy="pending?.choice === i + 1 || undefined"
        @click="!off && todo?.answerChoice(item, i + 1)"
      >
        {{ choice }}
        <span v-if="i + 1 === item.answer.pick" class="todo-pick-note">
          {{ item.owner }} would pick this
        </span>
        <span v-if="pending?.choice === i + 1" class="todo-tick">Sending…</span>
      </button>
    </div>
    <button
      v-else-if="!writing"
      type="button"
      class="todo-btn todo-btn-pick mt-4"
      :disabled="busy"
      @click="editor?.toggle()"
    >
      Write back
    </button>
    <button
      v-if="inSheet && choices.length"
      type="button"
      class="todo-own"
      :disabled="busy"
      :aria-expanded="writing"
      @click="editor?.toggle()"
    >
      Answer in your own words
    </button>
    <form v-if="writing" class="todo-write" @submit.prevent="!off && todo?.answerText(item, draft)">
      <textarea
        :value="draft"
        rows="2"
        maxlength="512"
        aria-label="Your answer"
        class="todo-input"
        placeholder="Write your answer…"
        :disabled="Boolean(pending)"
        @input="onInput"
      />
      <button
        :key="String(guarding)"
        type="submit"
        class="todo-btn todo-btn-pick"
        :disabled="off || !draft.trim()"
      >
        <span v-if="pending && !pending.choice" class="todo-tick">Sending…</span>
        Send
      </button>
    </form>
    <div v-if="fail" class="todo-fail" role="alert">
      <p>{{ fail.message }}</p>
      <button
        v-if="fail.canRetry && (fail.text ? writing : !writing)"
        type="button"
        :key="String(guarding)"
        class="todo-retry"
        :disabled="off || (fail.text && !draft.trim())"
        @click="!off && todo?.retry(item)"
      >
        Try again
      </button>
    </div>
  </template>
  <p v-else class="todo-mac">{{ fallback(item) }}</p>
</template>
