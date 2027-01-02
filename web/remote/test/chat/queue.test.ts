import { Outbox } from "#app/chat/outbox.ts";
import { DRAFTS_KEY, readKept } from "#app/chat/draft.ts";
import type { Item } from "#app/chat/upload.ts";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

class Request {
  static calls: Request[] = [];
  headers = new Map<string, string>();
  upload = new EventTarget();
  response?: unknown;
  status = 0;
  delay = 0;
  onloadend?: () => void;
  file?: File;
  open() {
    this.headers.clear();
  }
  setRequestHeader(name: string, value: string) {
    this.headers.set(name, value);
  }
  getResponseHeader() {
    return String(this.delay);
  }
  get op() {
    return this.headers.get("x-operation");
  }
  send(file: File) {
    this.file = file;
    Request.calls.push(this);
  }
  abort() {
    this.done(0);
  }
  done(
    status: number,
    delay = 0,
    response: unknown = { id: this.headers.get("x-file-id"), size: 1 },
  ) {
    this.status = status;
    this.delay = delay;
    this.response = response;
    this.onloadend?.();
  }
}
const flush = () => vi.advanceTimersByTimeAsync(0);
const latest = () => {
  const call = Request.calls.at(-1);
  assert.ok(call);
  return call;
};
const files = (...names: string[]) =>
  names.map((name) => new File(["a"], name)) as unknown as FileList;
const seat = "agent";
const item = (box: Outbox) => {
  const entry = box.kept.value.drafts[seat]?.files?.[0];
  assert.ok(entry);
  return entry;
};
const resume = async (box: Outbox) => {
  box.resume(seat);
  await flush();
  latest().done(204);
  await flush();
};
async function open() {
  localStorage.clear();
  vi.useFakeTimers();
  vi.stubGlobal("XMLHttpRequest", Request);
  const lock = vi.fn<() => void>();
  const box = new Outbox({
    post: async () => undefined,
    address: () => undefined,
    authorize: (x) => x.setRequestHeader("x-csrf", "fake"),
    lock,
  });
  await resume(box);
  box.write(seat, "draft");
  const pick = (names: string[], old?: Item) => box.uploads.pick(seat, files(...names), old);
  return { box, lock, pick };
}
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  Request.calls = [];
  localStorage.clear();
});

test("two files use one writer and stay bound to the edited draft", async () => {
  const { box, pick } = await open();
  pick(["a b", "b"]);
  await flush();
  const first = latest();
  assert.equal(first.file?.name, "a b");
  assert.equal(first.headers.get("x-file-name"), "a%20b");
  assert.equal(first.headers.get("x-csrf"), "fake");
  assert.equal(Request.calls.length, 2);
  box.write(seat, "changed");
  assert.equal(await box.send(seat), false);
  first.done(200);
  await flush();
  assert.equal(latest().file?.name, "b");
  latest().done(200);
  await flush();
  assert.equal(await box.send(seat), true);
  const sent = readKept().messages[0];
  assert.equal(sent?.id, first.headers.get("x-message-id"));
  assert.equal(sent?.text, "changed");
  assert.deepEqual(
    sent?.files?.map((f) => f.id),
    Request.calls.slice(1).map((r) => r.headers.get("x-file-id")),
  );
  box.pause();
});

test("a refused upload waits for manual retry and honors the deadline", async () => {
  const { box, pick } = await open();
  pick(["a"]);
  await flush();
  latest().done(429, 60);
  await flush();
  const one = item(box);
  box.uploads.retry(one);
  await vi.advanceTimersByTimeAsync(60000);
  assert.equal(Request.calls.length, 2);
  box.uploads.retry(one);
  await flush();
  assert.equal(latest().op, "check");
  latest().done(409);
  await flush();
  assert.equal(Request.calls.length, 3);
  assert.equal(item(box).ready, false);
  box.pause();
});

test("switching agents stops a writer and checks it on return", async () => {
  const { box, pick } = await open();
  pick(["a"]);
  await flush();
  box.resume("other");
  await flush();
  assert.equal(box.draftOf(seat), "draft");
  assert.equal(box.draftOf("other"), "");
  box.resume(seat);
  await flush();
  assert.equal(latest().op, "check");
  latest().done(200);
  await flush();
  assert.equal(item(box).ready, true);
  box.pause();
});

test.each([401, 408, 413, 503, 507])(
  "status %i keeps the draft and reports the problem",
  async (status) => {
    const { box, pick, lock } = await open();
    pick(["a"]);
    await flush();
    latest().done(status);
    await flush();
    assert.ok(item(box).issue);
    assert.equal(box.draftOf(seat), "draft");
    assert.equal(lock.mock.calls.length, Number(status === 401));
    assert.equal(Request.calls.length, 2);
    box.pause();
  },
);

test("a wrong receipt cannot enable Send", async () => {
  const { box, pick } = await open();
  pick(["a"]);
  await flush();
  latest().done(200, 0, { id: "wrong", size: 1 });
  await flush();
  assert.equal(item(box).ready, false);
  box.pause();
});

test("a file alone goes through the same outbox", async () => {
  const { box, pick } = await open();
  box.write(seat, "");
  pick(["file"]);
  await flush();
  latest().done(200);
  await flush();
  assert.equal(await box.send(seat), true);
  assert.equal(readKept().messages[0]?.text, "");
  box.pause();
});

test("reload checks the saved id and accepts only a matching re-pick", async () => {
  const { box, pick } = await open();
  pick(["a"]);
  await flush();
  const id = item(box).id;
  box.pause();
  const next = new Outbox({
    post: async () => undefined,
    address: () => undefined,
    authorize: () => undefined,
  });
  await resume(next);
  assert.equal(latest().op, "check");
  latest().done(404);
  await flush();
  assert.ok(item(next).pick);
  assert.equal(item(next).issue, "File missing");
  assert.ok(next.uploads.pick(seat, files("wrong"), item(next)));
  next.uploads.pick(seat, files("a"), item(next));
  await flush();
  latest().done(404);
  await flush();
  assert.equal(latest().op, "upload");
  assert.equal(latest().headers.get("x-file-id"), id);
  next.pause();
});

test("a sending message holds the file slots", async () => {
  const { box, pick } = await open();
  pick(["a"]);
  await flush();
  latest().done(200);
  await flush();
  assert.ok(await box.send(seat));
  assert.equal(pick(["b"]), "Wait for the previous files to send");
  box.pause();
});

test("a change to files while waiting for ownership keeps the draft", async () => {
  const { box, pick } = await open();
  pick(["a"]);
  await flush();
  latest().done(200);
  await flush();
  const gate = Promise.withResolvers<void>();
  vi.stubGlobal("navigator", {
    locks: {
      request: async (_: string, work: () => boolean) => {
        await gate.promise;
        return work();
      },
    },
  });
  const sent = box.send(seat);
  box.uploads.remove(item(box));
  gate.resolve();
  assert.equal(await sent, false);
  assert.equal(item(box).removing, true);
  box.pause();
});

test("a receipt clears a concurrent tab's notice", async () => {
  const { box, pick } = await open();
  pick(["a"]);
  await flush();
  const drafts = JSON.parse(localStorage.getItem(DRAFTS_KEY) ?? "{}");
  drafts[seat].files[0].issue = "Another tab is uploading";
  localStorage.setItem(DRAFTS_KEY, JSON.stringify(drafts));
  latest().done(200);
  await flush();
  assert.equal(item(box).issue, undefined);
  box.pause();
});
