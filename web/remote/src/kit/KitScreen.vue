<script setup lang="ts">
import { kNavbar, kNavbarBackLink, kPage } from "konsta/vue";

defineProps<{ title: string; backLabel?: string }>();
const emit = defineEmits<{ back: [] }>();
</script>

<template>
  <k-page class="kit-screen">
    <k-navbar large :title="title">
      <template v-if="backLabel" #left>
        <k-navbar-back-link
          component="button"
          type="button"
          :text="backLabel"
          show-text
          @click="emit('back')"
        />
      </template>
    </k-navbar>
    <slot />
  </k-page>
</template>
