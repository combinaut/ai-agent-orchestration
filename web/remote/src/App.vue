<script setup lang="ts">
import { lookOf } from "#app/platform.ts";
import { kApp, kNavbar, kPage } from "konsta/vue";

const look = lookOf(navigator.userAgent);
</script>

<template>
  <k-app :theme="look" class="h-dvh">
    <k-page>
      <k-navbar title="orch" />
    </k-page>
  </k-app>
</template>
