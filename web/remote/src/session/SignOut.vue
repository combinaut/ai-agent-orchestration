<script setup lang="ts">
import KitAction from "#app/kit/KitAction.vue";
import type { Session } from "#app/session/Session.ts";
import { useAction } from "#app/session/useAction.ts";

const { session } = defineProps<{ session: Session }>();
const { busy, error, run } = useAction(
  () => session.signOut(),
  "Could not sign out. Try again, or run orch remote off on the Mac.",
);
</script>

<template>
  <kit-action
    class="pt-1 px-safe-4 pb-3"
    label="Sign out"
    quiet
    :busy="busy"
    :error="error"
    @run="run"
  />
</template>
