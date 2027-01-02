import { useSettledPlace } from "#app/kit/useSettledPlace.ts";
import { ref, watch } from "vue";

/** Each keyed question gets fresh controls after its place settles. */
export function usePressGuard() {
  const guarding = ref(true);
  watch(
    useSettledPlace(),
    (exposed, _, cleanup) => {
      guarding.value = true;
      if (exposed) {
        const timer = setTimeout(() => {
          guarding.value = false;
        }, 600);
        cleanup(() => clearTimeout(timer));
      }
    },
    { flush: "sync" },
  );
  return guarding;
}
