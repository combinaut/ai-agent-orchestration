import { afterEach, vi } from "vitest";

afterEach(() => vi.unstubAllGlobals());

export class FakeStream extends EventTarget {
  static readonly CONNECTING = 0;
  static readonly CLOSED = 2;
  static all: FakeStream[] = [];
  readonly url: string;
  readyState = FakeStream.CONNECTING;

  constructor(url: string) {
    super();
    this.url = url;
    FakeStream.all.push(this);
  }

  close() {
    this.readyState = FakeStream.CLOSED;
  }

  send(event: string, data: unknown = null) {
    this.dispatchEvent(new MessageEvent(event, { data: JSON.stringify(data) }));
  }

  sendText(event: string, data: string) {
    this.dispatchEvent(new MessageEvent(event, { data }));
  }

  fail(readyState = FakeStream.CLOSED) {
    this.readyState = readyState;
    this.dispatchEvent(new Event("error"));
  }
}

/** Returns the newest stream that the page opened. */
export function fakeStreams() {
  FakeStream.all = [];
  vi.stubGlobal("EventSource", FakeStream);

  return () => {
    const newest = FakeStream.all.at(-1);

    if (!newest) {
      throw new Error("no stream");
    }

    return newest;
  };
}
