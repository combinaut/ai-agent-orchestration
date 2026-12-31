<script setup lang="ts">
import { isPairHere, showAddress } from "#app/address.ts";
import KitAction from "#app/kit/KitAction.vue";
import KitField from "#app/kit/KitField.vue";
import KitScreen from "#app/kit/KitScreen.vue";
import { pair, signIn } from "#app/session/passkey.ts";
import type { Session } from "#app/session/Session.ts";
import { useAction } from "#app/session/useAction.ts";
import { computed, ref } from "vue";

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
</script>

<template>
  <kit-screen :title="pairing ? 'Pair this device' : 'Sign in'">
    <main class="mx-auto flex max-w-md flex-col gap-4 p-4">
      <div v-if="unreachable" class="kit-banner mx-0! mt-0!" role="alert">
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
      <form v-if="pairing" class="flex flex-col gap-4" @submit.prevent="runPair">
        <p>Type the code that the Mac shows.</p>
        <kit-field v-model="code" label="Pairing code" :maxlength="16" />
        <kit-action label="Create passkey" submit :busy="busy" :error="pairError" />
      </form>
      <template v-else>
        <p v-if="paired" role="status">This device is paired. Now sign in.</p>
        <p v-else>Sign in with the passkey of this device.</p>
        <kit-action label="Sign in" :busy="busy" :error="signInError" @run="runSignIn" />
      </template>
      <button
        type="button"
        class="kit-link min-h-11 self-center px-3"
        :disabled="busy"
        @click="switchForm"
      >
        {{ pairing ? "Back to sign in" : "Pair this device" }}
      </button>
    </main>
  </kit-screen>
</template>
