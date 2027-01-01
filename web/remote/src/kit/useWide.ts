import { onScopeDispose, readonly, ref } from "vue";

/** True from 700 px, where a list and its detail stand side by side. */
export function useWide() {
  const query = matchMedia("(min-width: 700px)");
  const wide = ref(query.matches);
  const update = () => {
    wide.value = query.matches;
  };
  query.addEventListener("change", update);
  onScopeDispose(() => query.removeEventListener("change", update));

  return readonly(wide);
}
