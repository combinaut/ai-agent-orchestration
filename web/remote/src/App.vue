<script setup lang="ts">
import Frame from "#app/Frame.vue";
import { useEdges } from "#app/kit/edges.ts";
import KitBar from "#app/kit/KitBar.vue";
import KitShapePage from "#app/kit/KitShapePage.vue";
import { Live } from "#app/live/Live.ts";
import LiveState from "#app/live/LiveState.vue";
import { lookOf } from "#app/platform.ts";
import { type Phase, Session } from "#app/session/Session.ts";
import SignIn from "#app/session/SignIn.vue";
import { useActivity } from "#app/session/useActivity.ts";
import { usePageVisits } from "#app/session/usePageVisits.ts";
import { kApp } from "konsta/vue";
import { watch } from "vue";

const look = lookOf(navigator.userAgent);
const live: Live = new Live({
  check: () => session.check(),
  lock: () => session.lock(),
  post: (path, body) => session.post(path, body),
  isConfirmed: () => session.isConfirmed.value,
});
const session: Session = new Session({
  clear: () => live.clear(),
  forget: () => live.chat.forgetKept(),
});
const { phase } = session;
const { todo: pause } = live.shown;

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
    const arrived = session.arrive();

    if (phase.value !== "out") {
      live.come();
    }

    await arrived;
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
    <div v-else-if="phase !== 'out'" class="kit-screen kit-screen-tab">
      <kit-bar :scrolled="0"><live-state :pause="pause" /></kit-bar>
      <kit-shape-page />
    </div>
    <transition name="kit-signin">
      <sign-in v-if="phase === 'out'" :session="session" />
    </transition>
  </k-app>
</template>
