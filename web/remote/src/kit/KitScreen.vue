<script setup lang="ts">
import KitBar from "#app/kit/KitBar.vue";
import { useScrolled } from "#app/kit/useScrolled.ts";
import { kPage } from "konsta/vue";

defineProps<{ title: string; backLabel?: string }>();
const emit = defineEmits<{ back: [] }>();
const { scrolled, follow } = useScrolled();
</script>

<template>
  <div class="kit-screen" :class="{ 'kit-screen-tab': !backLabel }">
    <kit-bar :back-label="backLabel" :scrolled="scrolled" @back="emit('back')">
      <h1 class="kit-bar-names kit-bar-title">{{ title }}</h1>
      <slot name="state" />
    </kit-bar>
    <k-page class="kit-page" @scroll.passive="follow">
      <slot />
    </k-page>
  </div>
</template>
