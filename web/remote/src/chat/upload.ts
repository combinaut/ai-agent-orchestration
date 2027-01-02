export const MIB = 1024 * 1024;
export interface Item {
  id: string;
  name: string;
  size: number;
  video: boolean;
  ready: boolean;
  issue?: string;
  pick?: boolean;
  until?: number;
  removing?: boolean;
}

export function clean(raw: string) {
  const name = raw.replace(/[\p{Cc}\p{Bidi_Control}\u2028\u2029/\\]/gu, "");
  const suffix = name.match(/\.[a-zA-Z0-9]{1,127}$/)?.[0] ?? "";
  const bytes = new TextEncoder();
  let room = 128 - suffix.length,
    stem = "";
  for (const char of name.slice(0, name.length - suffix.length)) {
    room -= bytes.encode(char).length;
    if (room < 0) {
      break;
    }
    stem += char;
  }
  return stem + suffix;
}
export function refusal({ size, name }: Pick<File, "size" | "name">, items: { size: number }[]) {
  if (items.length >= 4) {
    return "Only 4 files per message";
  }
  if (!name.trim()) {
    return "Choose a file with a name";
  }
  if (!size) {
    return "This file is empty";
  }
  if (size > 512 * MIB) {
    return "Choose a file up to 512 MiB";
  }
  if (items.reduce((sum, item) => sum + item.size, size) > 1024 * MIB) {
    return "Only 1 GiB per message";
  }
}
export function problem(status: number, retryUpload = false) {
  if (retryUpload && (status === 404 || status === 409)) {
    return "Upload stopped";
  }
  const words: Record<number, string> = {
    0: "Connection lost",
    401: "Sign in again",
    410: "Sign in again",
    408: "Upload timed out",
    409: "Still finishing",
    413: "File or message too large",
    422: "File refused",
    429: "Too many requests",
    503: "Mac is busy",
    507: "Mac is out of space",
    404: "File missing",
  };
  return words[status] ?? "Upload failed";
}

export interface Access {
  authorize?: ((xhr: XMLHttpRequest) => void) | undefined;
  lock?: () => void;
}

interface Request {
  message: string;
  item: string;
  operation: "upload" | "check" | "cancel";
  file?: File;
  progress?: (n: number) => void;
}

export function transfer(access: Access, signal: AbortSignal, request: Request) {
  const { message, item, operation, file, progress } = request;
  const xhr = new XMLHttpRequest();
  return new Promise<XMLHttpRequest>((resolve) => {
    xhr.open("POST", "/api/chat/upload");
    access.authorize?.(xhr);
    xhr.timeout = file ? 1800000 : 10000;
    xhr.responseType = "json";
    xhr.setRequestHeader("x-message-id", message);
    xhr.setRequestHeader("x-file-id", item);
    xhr.setRequestHeader("x-operation", operation);
    if (file) {
      xhr.setRequestHeader("x-file-name", encodeURIComponent(clean(file.name)));
      xhr.setRequestHeader("x-file-size", String(file.size));
      xhr.upload.addEventListener("progress", (e) =>
        progress?.(e.loaded === e.total ? 100 : Math.floor((100 * e.loaded) / file.size)),
      );
    }
    const abort = () => xhr.abort();
    signal.addEventListener("abort", abort);
    xhr.onloadend = () => {
      signal.removeEventListener("abort", abort);
      resolve(xhr);
    };
    xhr.send(file ?? null);
  });
}

export function fileSize(bytes: number) {
  if (bytes < 1024) {
    return bytes + " B";
  }
  return bytes < 1048576
    ? Math.ceil(bytes / 1024) + " KB"
    : Number((bytes / 1048576).toFixed(1)) + " MB";
}
