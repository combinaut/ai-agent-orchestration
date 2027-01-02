import { computed, ref, shallowRef, watch } from "vue";

/** Keeps the picked item by its id. An item that is gone is forgotten, or stays as it was last. */
export function useSelection<Item extends { id: string }>(
  items: () => readonly Item[],
  { keepsGone = false } = {},
) {
  const id = ref<string>();
  /** The id of the last pick. It stays when the item goes on under another id. */
  const key = ref<string>();
  const last = shallowRef<Item>();
  const found = computed(() => items().find((item) => item.id === id.value));
  const picked = computed(() => found.value ?? last.value);
  const pickedOrFirst = computed(() => picked.value ?? items()[0]);
  const isGone = computed(() => !found.value && last.value !== undefined);

  watch(found, (item) => {
    if (item && keepsGone) {
      last.value = item;
    } else if (!item && !last.value) {
      id.value = undefined;
    }
  });

  function pick(next?: string) {
    if (next !== id.value) {
      id.value = next;
      key.value = next;
      last.value = undefined;
    }
  }

  /** The picked item goes on under another id. */
  function goOn(next: string) {
    id.value &&= next;
  }

  return { picked, pickedOrFirst, isGone, key, pick, goOn };
}
