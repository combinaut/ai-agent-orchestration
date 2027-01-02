<script setup lang="ts">
import type { Message } from "#app/chat/draft.ts";
import { photos, forgetPhoto } from "#app/chat/photos.ts";
import { load } from "#app/chat/previews.ts";
import { fileSize, type Item } from "#app/chat/upload.ts";
import type { Chat } from "#app/live/Chat.ts";
import {
  inject,
  onMounted,
  onBeforeUnmount,
  ref,
  shallowReactive,
  useTemplateRef,
  watch,
} from "vue";

interface Detail extends Pick<Item, "id" | "name" | "size"> {
  kind: string;
  preview: boolean;
  gone: boolean;
}
const { message } = defineProps<{ message: Message }>();
const chat = inject<Chat>("chat");
const group = useTemplateRef("group");
const viewer = useTemplateRef("viewer");
const name = ref("");
const details = shallowReactive(new Map<string, Detail>());
const visible = shallowReactive(new Map<string, Item>());
const pictures = shallowReactive(new Map<string, HTMLCanvasElement>());
const id = message.id;
let catalog: AbortController | undefined;
let zoom: AbortController | undefined;
const pending = new Map<string, AbortController>();
const kind = (item: Item) =>
  details.get(item.id)?.kind ?? item.name.match(/\.([a-z0-9]+)$/i)?.[1] ?? "bin";
const photo = (item: Item) => /^(jpe?g|png|gif|heic|heif|webp|avif|bmp|tiff?)$/i.test(kind(item));
const source = (item: Item) => pictures.get(item.id) ?? photos.get(item.id);
function draw(el: HTMLCanvasElement, picture: HTMLCanvasElement) {
  el.width = picture.width;
  el.height = picture.height;
  el.getContext("2d")?.drawImage(picture, 0, 0);
}
const vDraw = {
  mounted: (el: HTMLCanvasElement, { value }: { value: HTMLCanvasElement }) => draw(el, value),
  updated: (
    el: HTMLCanvasElement,
    { value, oldValue }: { value: HTMLCanvasElement; oldValue: HTMLCanvasElement },
  ) => {
    if (value !== oldValue) {
      draw(el, value);
    }
  },
};
function refresh(recover = false) {
  catalog?.abort();
  const control = new AbortController();
  catalog = control;
  load(
    control.signal,
    () => chat?.post("/api/chat/files", { ids: [id] }, control),
    async (response) => {
      if (!response.ok) {
        return;
      }
      const [row] = await response.json();
      if (control.signal.aborted || row?.id !== id) {
        return;
      }
      showFiles(row.files, recover);
    },
  );
}
function showFiles(files: Detail[], recover: boolean) {
  for (const file of files) {
    details.set(file.id, file);
    if (!file.preview && file.gone && !pictures.has(file.id)) {
      clear(file.id);
    }
  }
  if (recover) {
    return;
  }
  for (const item of visible.values()) {
    small(item);
  }
}
function clear(key: string) {
  pending.get(key)?.abort();
  pending.delete(key);
  pictures.delete(key);
  forgetPhoto(key);
}
function image(item: Item, large: boolean, control: AbortController) {
  const file = item.id;
  load(
    control.signal,
    () => chat?.post("/api/chat/preview", { id, file, large }, control),
    async (response) => {
      if (response.status === 404) {
        if (large) {
          viewer.value?.close();
        } else {
          clear(file);
        }
        refresh(true);
      } else if (response.ok) {
        await paint(response, control.signal, large ? undefined : file);
      }
    },
  );
}
const valid = (blob: Blob, thumbnail: boolean) =>
  blob.type === "image/jpeg" && blob.size <= (thumbnail ? 192 * 1024 : 2 * 1024 * 1024);
async function paint(response: Response, signal: AbortSignal, file?: string) {
  const blob = await response.blob();
  if (!valid(blob, !!file)) {
    return;
  }
  const bitmap = await createImageBitmap(blob);
  try {
    if (signal.aborted) {
      return;
    }
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    canvas.getContext("2d")?.drawImage(bitmap, 0, 0);
    if (file === undefined) {
      viewer.value?.querySelector("canvas")?.replaceWith(canvas);
    } else {
      pictures.set(file, canvas);
      forgetPhoto(file);
    }
  } finally {
    bitmap.close();
  }
}
function small(item: Item) {
  const key = item.id;
  if (!details.get(key)?.preview || pending.has(key)) {
    return;
  }
  const control = new AbortController();
  pending.set(key, control);
  image(item, false, control);
}
function close() {
  zoom?.abort();
  const canvas = viewer.value?.querySelector("canvas");
  if (canvas) {
    canvas.width = 0;
  }
  selected?.focus({ preventScroll: true });
  selected = undefined;
}
let selected: HTMLElement | undefined;
function open(item: Item, event: MouseEvent) {
  const canvas = viewer.value?.querySelector("canvas");
  const local = source(item);
  if (!local || !canvas) {
    return;
  }
  selected = event.currentTarget as HTMLElement;
  selected.focus({ preventScroll: true });
  name.value = item.name;
  draw(canvas, local);
  viewer.value?.showModal();
  const control = new AbortController();
  zoom = control;
  const detail = details.get(item.id);
  if (detail?.preview && !detail.gone) {
    image(item, true, control);
  }
}
let y = 0;
function swipe(event: TouchEvent) {
  if ((event.changedTouches[0]?.clientY ?? 0) - y > 80) {
    viewer.value?.close();
  }
}
let observer: IntersectionObserver;
onMounted(() => {
  observer = new IntersectionObserver((entries) => {
    for (const { target, isIntersecting } of entries) {
      const item = message.files?.[Number((target as HTMLElement).dataset.index)];
      if (!item) {
        continue;
      }
      if (isIntersecting) {
        visible.set(item.id, item);
        small(item);
      } else {
        visible.delete(item.id);
        clear(item.id);
      }
    }
  });
  for (const el of group.value?.children ?? []) {
    observer.observe(el);
  }
});
watch(
  () => visible.size > 0 && message.state !== "sending",
  (show, _, cleanup) => {
    if (show) {
      refresh();
      cleanup(() => catalog?.abort());
    } else {
      details.clear();
    }
  },
);
onBeforeUnmount(() => {
  observer.disconnect();
  zoom?.abort();
  for (const control of pending.values()) {
    control.abort();
  }
});
</script>
<template>
  <span ref="group" class="chat-files">
    <button
      v-for="(item, i) in message.files"
      :key="item.id"
      type="button"
      :data-index="i"
      :aria-label="item.name + (details.get(item.id)?.gone ? ' · File gone' : '')"
      :class="{ snapshot: photo(item) }"
      :disabled="!source(item)"
      @click="open(item, $event)"
    >
      <canvas v-if="source(item)" v-draw="source(item) as HTMLCanvasElement" />
      <span :class="{ 'sr-only': photo(item) && source(item) && !details.get(item.id)?.gone }">
        <strong dir="auto">{{ item.name }}</strong>
        <span>{{ kind(item).toUpperCase() }} · {{ fileSize(item.size) }}</span>
        <span v-if="details.get(item.id)?.gone">File gone</span>
      </span>
    </button>
  </span>
  <dialog
    ref="viewer"
    class="chat-viewer"
    :aria-label="name"
    @close="close"
    @keydown.esc.stop
    @touchstart.stop="
      y = $event.touches.length === 1 ? ($event.touches[0]?.clientY ?? Infinity) : Infinity
    "
    @touchend="swipe"
  >
    <canvas width="0" />
    <button type="button" aria-label="Close" @click="viewer?.close()">×</button>
  </dialog>
</template>
