import { getCurrentInstance, onMounted, onScopeDispose, ref } from "vue";

/** Each keyed question gets fresh controls after its place settles. */
export function usePressGuard() {
  const instance = getCurrentInstance();
  const guarding = ref(true);
  let frame: number;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;

  onMounted(() => {
    const parent = (instance?.proxy?.$el as Node | undefined)?.parentElement;
    frame = requestAnimationFrame(async () => {
      const place = parent?.closest(".kit-sheet-card, [data-move]");
      const movement = place?.getAnimations() ?? [];
      if (movement.length) {
        await Promise.allSettled(movement.map((animation) => animation.finished));
      }
      if (!disposed) {
        timer = setTimeout(() => {
          guarding.value = false;
        }, 600);
      }
    });
  });
  onScopeDispose(() => {
    disposed = true;
    cancelAnimationFrame(frame);
    clearTimeout(timer);
  });

  return guarding;
}
