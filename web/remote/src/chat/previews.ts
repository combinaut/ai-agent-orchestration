const queue = new Set<() => void>();
let active = 0;

function pump() {
  if (active < 2) {
    queue.values().next().value?.();
  }
}

export function load(signal: AbortSignal, work: () => Promise<void>) {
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
