<script setup lang="ts">
import Frame from "#app/Frame.vue";
import { lookOf } from "#app/platform.ts";
import { Session } from "#app/session/Session.ts";
import SignIn from "#app/session/SignIn.vue";
import { usePageVisits } from "#app/session/usePageVisits.ts";
import { kApp } from "konsta/vue";

const look = lookOf(navigator.userAgent);
const session = new Session(() => {});
const { phase } = session;

usePageVisits({
  come() {
    void session.arrive();
  },
  leave() {
    session.stopCheck();
  },
});
</script>

<template>
  <k-app :theme="look" class="h-dvh min-h-0!">
    <frame v-if="phase === 'in'" :session="session" />
    <sign-in v-else-if="phase === 'out'" :session="session" />
    <p v-else class="p-4" role="status">Connecting…</p>
  </k-app>
</template>
