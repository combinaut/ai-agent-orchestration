<script setup lang="ts">
import Frame from "#app/Frame.vue";
import { useEdges } from "#app/kit/edges.ts";
import KitShapePage from "#app/kit/KitShapePage.vue";
import { Live } from "#app/live/Live.ts";
import { lookOf } from "#app/platform.ts";
import { type Phase, Session } from "#app/session/Session.ts";
import SignIn from "#app/session/SignIn.vue";
import { useActivity } from "#app/session/useActivity.ts";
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
useEdges();
useActivity(() => session.used());
usePageVisits({
  async come() {
    await session.arrive();
    follow(phase.value);
  },
  leave() {
    live.pause();
    session.leave();
  },
});
</script>

<template>
  <k-app :theme="look" class="kit-app h-dvh min-h-0!">
    <frame v-if="phase === 'in'" :session="session" :live="live" />
    <kit-shape-page v-else-if="phase !== 'out'" text="Connecting…" />
    <transition name="kit-signin">
      <sign-in v-if="phase === 'out'" :session="session" />
    </transition>
  </k-app>
</template>
