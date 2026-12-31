import { Told } from "#app/session/passkey.ts";
import { ref } from "vue";

/** Runs one action at a time and keeps the text of its failure. */
export function useAction(action: () => Promise<void>, failure: string) {
  const busy = ref(false);
  const error = ref("");

  async function run() {
    if (busy.value) {
      return;
    }

    busy.value = true;
    error.value = "";

    try {
      await action();
    } catch (problem) {
      error.value = problem instanceof Told ? problem.message : failure;
    } finally {
      busy.value = false;
    }
  }

  const forget = () => {
    error.value = "";
  };

  return { busy, error, run, forget };
}
