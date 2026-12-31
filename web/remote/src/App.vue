<script setup lang="ts">
import Frame from "#app/Frame.vue";
import { Live } from "#app/live/Live.ts";
import { lookOf } from "#app/platform.ts";
import { type Phase, Session } from "#app/session/Session.ts";
import SignIn from "#app/session/SignIn.vue";
import { usePageVisits } from "#app/session/usePageVisits.ts";
import { kApp } from "konsta/vue";
import { watch } from "vue";

const look = lookOf(navigator.userAgent);
const live: Live = new Live({ check: () => session.check(), lock: () => session.lock() });
const session: Session = new Session(() => live.clear());
const { phase } = session;

function follow(now: Phase) {
  if (now === "in") {
    live.start();
  }
}

watch(phase, follow);
usePageVisits({
  async come() {
    const answer = await session.arrive();

    if (answer === "in" || answer === "unreachable") {
      follow(phase.value);
    }
  },
  leave() {
    live.close();
    session.stopCheck();
  },
});
</script>

<template>
  <k-app :theme="look" class="h-dvh min-h-0!">
    <frame v-if="phase === 'in'" :session="session" :live="live" />
    <sign-in v-else-if="phase === 'out'" :session="session" />
    <p v-else class="p-4" role="status">Connecting…</p>
  </k-app>
</template>
