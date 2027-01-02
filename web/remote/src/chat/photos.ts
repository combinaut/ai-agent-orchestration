import { shallowReactive } from "vue";
import { MIB } from "#app/chat/upload.ts";

export const photos = shallowReactive(new Map<string, HTMLCanvasElement>());
export const photoEdge = 324;
const waiting = new Map<string, File>();
let decoding = false;

export function preview(id: string, file: File) {
  if (!file.type.startsWith("image/") || file.size > 20 * MIB) {
    return;
  }
  waiting.set(id, file);
  if (!decoding) {
    void draw();
  }
}

async function draw() {
  decoding = true;
  const next = waiting.entries().next().value;
  if (!next) {
    decoding = false;
    return;
  }
  const [id, file] = next;
  try {
    const bitmap = await createImageBitmap(file);
    try {
      render(id, file, bitmap);
    } finally {
      bitmap.close();
    }
  } catch {
    // Unsupported formats keep their file card.
  } finally {
    waiting.delete(id);
    void draw();
  }
}

function render(id: string, file: File, bitmap: ImageBitmap) {
  if (waiting.get(id) !== file) {
    return;
  }
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = photoEdge;
  const { width, height } = bitmap;
  const edge = Math.min(width, height);
  canvas
    .getContext("2d")
    ?.drawImage(
      bitmap,
      (width - edge) / 2,
      (height - edge) / 2,
      edge,
      edge,
      0,
      0,
      photoEdge,
      photoEdge,
    );
  const oldest = photos.keys().next().value;
  if (oldest && photos.size >= 4) {
    photos.delete(oldest);
  }
  photos.set(id, canvas);
}
export function forgetPhoto(id: string) {
  waiting.delete(id);
  photos.delete(id);
}
export function leavePhotos() {
  waiting.clear();
  photos.clear();
}
