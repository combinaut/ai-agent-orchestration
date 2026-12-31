import { computed, ref, watch } from "vue";

/** Keeps the picked item by its id and forgets it when the item is gone. */
export function useSelection<Item extends { id: string }>(items: () => readonly Item[]) {
  const id = ref<string>();
  const picked = computed(() => items().find((item) => item.id === id.value));
  const pickedOrFirst = computed(() => picked.value ?? items()[0]);

  watch(picked, (item) => {
    if (!item) {
      id.value = undefined;
    }
  });

  function pick(next?: string) {
    id.value = next;
  }

  return { picked, pickedOrFirst, pick };
}
