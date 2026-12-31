import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { type HTMLButtonElement, Window } from "happy-dom";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

const script = readFileSync(
  new URL("../../../src/external/remote/app.js", import.meta.url),
  "utf8",
);
const tick = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const rows = `<header><p><time datetime="2026-01-01T12:00:00Z">12:00</time></p></header>
  <button class="row" data-id="1" data-name="One"></button>
  <button class="row" data-id="2" data-name="Two"></button>`;

function sources(window: Window) {
  const streams: Source[] = [];
  class Source extends window.EventTarget {
    static readonly CLOSED = 2;
    readyState = 1;
    onerror?: () => void;
    close = vi.fn<() => void>();
    constructor() {
      super();
      streams.push(this);
    }
    frame(content: string) {
      this.dispatchEvent(
        new window.MessageEvent("agents", { data: `<div id="agents-root">${content}</div>` }),
      );
    }
    disconnect() {
      this.readyState = Source.CLOSED;
      this.onerror?.();
    }
  }

  return { Source, streams };
}

function visibilityFor(window: Window) {
  const { document } = window;

  return function visibility(value: "hidden" | "visible") {
    Object.defineProperty(document, "visibilityState", { configurable: true, value });
    document.dispatchEvent(new window.Event("visibilitychange"));
  };
}

function start() {
  vi.useFakeTimers();
  const window = new Window();
  const { document, DOMParser, CSS } = window;
  document.body.innerHTML = `<meta name="csrf"><div id="agents-root">${rows}</div>
    <div id="stream-note"></div>${["top", "name", "role", "meta", "dot", "state", "ai", "time"].map((id) => `<div id="d-${id}"></div>`).join("")}`;
  const { Source, streams } = sources(window);
  const reload = vi.fn<() => void>();
  const replace = vi.fn<(url: string) => void>();
  const fetch = vi.fn<(url: string, init: RequestInit) => Promise<Response>>(
    (_url: string, { signal }: RequestInit) =>
      new Promise<Response>((_, reject) =>
        signal?.addEventListener("abort", () => reject(new Error("aborted"))),
      ),
  );
  runInNewContext(script, {
    window,
    document,
    CSS,
    DOMParser,
    EventSource: Source,
    fetch,
    location: { reload, replace },
    setTimeout,
    clearTimeout,
    AbortController,
    matchMedia: () => ({ matches: true }),
  });

  return { window, document, streams, fetch, reload, replace, visibility: visibilityFor(window) };
}

afterEach(() => {
  vi.useRealTimers();
});

test("locked closes the stream and returns to sign-in without retrying", async () => {
  const { window, streams, replace, fetch } = start();
  streams[0]?.dispatchEvent(new window.Event("locked"));
  assert.equal(streams[0]?.close.mock.calls.length, 1);
  assert.deepEqual(replace.mock.calls, [["/"]]);
  await tick(15000);
  assert.equal(fetch.mock.calls.length, 0);
  assert.equal(streams.length, 1);
});

test("persisted pageshow reopens a hidden page once", () => {
  const { window, streams } = start();
  window.dispatchEvent(new window.Event("pagehide"));
  assert.equal(streams[0]?.close.mock.calls.length, 1);
  window.dispatchEvent(new window.Event("pageshow"));
  assert.equal(streams.length, 1);
  const show = Object.assign(new window.Event("pageshow"), { persisted: true });
  window.dispatchEvent(show);
  window.dispatchEvent(show);
  assert.equal(streams.length, 2);
});

test("a frame resets the next retry delay to 1500 ms", async () => {
  const { streams, fetch } = start();
  fetch.mockRejectedValue(new Error("offline"));
  streams[0]?.disconnect();
  await tick(1500);
  assert.equal(streams.length, 2);
  streams[1]?.frame(rows);
  streams[1]?.disconnect();
  await tick(1499);
  assert.equal(streams.length, 2);
  await tick(1);
  assert.equal(streams.length, 3);
});

test("bounds open and probe, retries three times and offers Reload", async () => {
  const { streams, fetch, document, reload } = start();
  for (const delay of [1500, 3000, 6000, 0]) {
    const count = streams.length;
    await tick(7999);
    assert.equal(fetch.mock.calls.length, count - 1);
    assert.match(document.body.textContent, /Reconnecting/);
    await tick(1);
    assert.equal(streams.at(-1)?.close.mock.calls.length, 1);
    const signal = fetch.mock.lastCall?.[1].signal;
    await tick(3999);
    assert.equal(signal?.aborted, false);
    await tick(1);
    assert.equal(signal?.aborted, true);
    if (delay) {
      await tick(delay - 1);
      assert.equal(streams.length, count);
      await tick(1);
      assert.equal(streams.length, count + 1);
    }
  }
  await tick(60000);
  assert.equal(streams.length, 4);
  const button = document.querySelector<HTMLButtonElement>("button.btn");
  assert(button);
  assert.equal(button.textContent, "Reload");
  button.click();
  assert.equal(reload.mock.calls.length, 1);
});

test("hiding closes the stream and aborts probes, showing opens once", async () => {
  const { streams, visibility, fetch } = start();
  visibility("hidden");
  assert.equal(streams[0]?.close.mock.calls.length, 1);
  await tick(9000);
  assert.equal(fetch.mock.calls.length, 0);
  visibility("visible");
  visibility("visible");
  assert.equal(streams.length, 2);
  await tick(8000);
  visibility("hidden");
  assert.equal(fetch.mock.lastCall?.[1].signal?.aborted, true);
  await tick(20000);
  assert.equal(streams.length, 2);
  visibility("visible");
  assert.equal(streams.length, 3);
});

test("selection keeps stale time during reconnect and stale empty headings agree", async () => {
  const { streams, visibility, document, fetch } = start();
  streams[0]?.frame(rows);
  await tick(9000);
  assert.equal(fetch.mock.calls.length, 0);
  visibility("hidden");
  assert.equal(streams[0]?.close.mock.calls.length, 1);
  visibility("visible");
  document.querySelectorAll("button")[1]?.click();
  assert.equal(document.querySelectorAll('.row.on[aria-current="true"]').length, 1);
  assert.equal(document.getElementById("d-name")?.textContent, "Two");
  assert(document.querySelector("#d-meta.stale"));
  assert.equal(
    document.querySelector("#d-time time")?.getAttribute("datetime"),
    "2026-01-01T12:00:00Z",
  );
  streams[1]?.frame(
    '<p class="banner" role="alert">Last updated</p><article class="card"><h2>No agents running</h2></article>',
  );
  assert.equal(document.getElementById("d-name")?.textContent, "No agents running");
});
