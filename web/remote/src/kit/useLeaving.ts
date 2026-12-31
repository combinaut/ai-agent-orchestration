import { computed, onScopeDispose, shallowRef, watch } from "vue";

/** Longer than the slide of a page or a sheet. */
const LEAVE_MS = 700;

/** Keeps the last item while its page or sheet slides out. */
export function useLeaving<Item>(current: () => Item | undefined) {
  const last = shallowRef<Item>();
  let timer: ReturnType<typeof setTimeout> | undefined;

  watch(
    current,
    function keep(item) {
      clearTimeout(timer);

      if (item === undefined) {
        timer = setTimeout(() => {
          last.value = undefined;
        }, LEAVE_MS);
      } else {
        last.value = item;
      }
    },
    { immediate: true, flush: "sync" },
  );
  onScopeDispose(() => clearTimeout(timer));

  return computed(() => current() ?? last.value);
}
