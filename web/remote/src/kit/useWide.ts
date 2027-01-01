import { WIDE } from "#app/kit/layouts.ts";
import { onScopeDispose, readonly, ref } from "vue";

/** True where a list and its detail stand side by side. */
export function useWide() {
  const query = matchMedia(WIDE);
  const wide = ref(query.matches);
  const update = () => {
    wide.value = query.matches;
  };
  query.addEventListener("change", update);
  onScopeDispose(() => query.removeEventListener("change", update));

  return readonly(wide);
}
