<script setup lang="ts">
import { isPairHere, showAddress } from "#app/address.ts";
import KitAction from "#app/kit/KitAction.vue";
import KitField from "#app/kit/KitField.vue";
import KitIcon from "#app/kit/KitIcon.vue";
import KitShapePage from "#app/kit/KitShapePage.vue";
import { isCalm, spring } from "#app/kit/spring.ts";
import { pair, signIn } from "#app/session/passkey.ts";
import type { Session } from "#app/session/Session.ts";
import { useAction } from "#app/session/useAction.ts";
import { computed, onMounted, ref, useTemplateRef } from "vue";

const { session } = defineProps<{ session: Session }>();
const { unreachable, isChecking } = session;
const pairing = ref(isPairHere());
const paired = ref(false);
const code = ref("");
const forgetCode = () => {
  code.value = "";
};

function showForm(forPairing: boolean) {
  pairing.value = forPairing;
  showAddress(forPairing ? "pair" : "");
}

function switchForm() {
  forgetCode();
  forgetSignInError();
  forgetPairError();
  showForm(!pairing.value);
}

const {
  busy: signingIn,
  error: signInError,
  run: runSignIn,
  forget: forgetSignInError,
} = useAction(() => session.alone(() => signIn(session)), "Could not sign in. Try again.");

const {
  busy: creating,
  error: pairError,
  run: runPair,
  forget: forgetPairError,
} = useAction(async () => {
  await session.alone(() => pair(session, code.value.trim(), forgetCode));
  paired.value = true;
  showForm(false);
}, "Could not pair. Check the code and try again.");

const busy = computed(() => signingIn.value || creating.value || isChecking.value);
const panel = useTemplateRef<HTMLElement>("panel");

onMounted(() => {
  if (panel.value && !isCalm()) {
    spring(panel.value, { axis: "y", to: 0, from: 160, damping: 0.9 });
  }
});
</script>

<template>
  <div class="kit-signin" :class="{ 'kit-signin-pair': pairing }">
    <kit-shape-page v-if="!pairing" />
    <main class="kit-signin-in">
      <div ref="panel" class="kit-signin-panel">
        <div v-if="unreachable" class="kit-banner mx-0! mt-0! mb-6 w-full" role="alert">
          The Mac does not answer.
          <button
            type="button"
            class="kit-link min-h-11 min-w-11"
            :disabled="busy"
            @click="session.check()"
          >
            Try again
          </button>
        </div>
        <div class="kit-signin-icon" aria-hidden="true">
          <kit-icon name="agents" />
        </div>
        <h1>{{ pairing ? "Pair this device" : "Sign in" }}</h1>
        <form v-if="pairing" class="flex w-full flex-col gap-4" @submit.prevent="runPair">
          <p class="kit-signin-text">Type the code that the Mac shows.</p>
          <kit-field v-model="code" label="Pairing code" :maxlength="16" />
          <kit-action label="Create passkey" submit :busy="busy" :error="pairError" />
        </form>
        <template v-else>
          <p v-if="paired" class="kit-signin-text" role="status">
            This device is paired. Now sign in.
          </p>
          <p v-else class="kit-signin-text">Sign in with the passkey of this device.</p>
          <kit-action
            class="w-full"
            label="Sign in"
            :busy="busy"
            :error="signInError"
            @run="runSignIn"
          />
        </template>
        <button type="button" class="kit-link min-h-11 px-3" :disabled="busy" @click="switchForm">
          {{ pairing ? "Back to sign in" : "Pair this device" }}
        </button>
      </div>
    </main>
  </div>
</template>
