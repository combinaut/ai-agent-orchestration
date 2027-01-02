const queue = new Set<() => void>();
let active = 0;

function pump() {
  if (active < 2) {
    queue.values().next().value?.();
  }
}

function schedule(signal: AbortSignal, work: () => Promise<void>) {
  function cancel() {
    queue.delete(start);
  }
  function start() {
    cancel();
    signal.removeEventListener("abort", cancel);
    active++;
    void work()
      .catch(() => undefined)
      .finally(() => {
        active--;
        pump();
      });
  }
  queue.add(start);
  signal.addEventListener("abort", cancel, { once: true });
  pump();
}

export function load(
  signal: AbortSignal,
  request: () => Promise<Response | undefined> | undefined,
  receive: (response: Response) => Promise<void>,
) {
  let retried = false;
  async function run() {
    const response = await request();
    if (!response || signal.aborted) {
      return;
    }
    if (response.status === 429 && !retried) {
      retried = true;
      const seconds = Math.max(1, Math.min(60, Number(response.headers.get("retry-after")) || 1));
      const timer = setTimeout(() => schedule(signal, run), seconds * 1000);
      signal.addEventListener("abort", () => clearTimeout(timer), { once: true });
      return;
    }
    await receive(response);
  }
  schedule(signal, run);
}
