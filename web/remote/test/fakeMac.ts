import { afterEach, vi } from "vitest";

export type Reply = Response | Error | "silent" | Promise<Response>;
interface Call {
  path: string;
  csrf: string | null;
  body: unknown;
}

afterEach(() => vi.unstubAllGlobals());

export const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
export const signedOut = (csrf = "t-out") =>
  json({ signed_in: false, csrf, seconds_left: 0, device: null });
export const signedIn = (seconds_left = 300, csrf = "t-in", device = "phone") =>
  json({ signed_in: true, csrf, seconds_left, device });

/** Answers each path from its own list, in order. "silent" answers only an abort. */
export function fakeMac(replies: Record<string, Reply[]>) {
  const calls: Call[] = [];

  function answer(path: string, init: RequestInit = {}) {
    const csrf = new Headers(init.headers).get("X-CSRF");
    calls.push({ path, csrf, body: init.body ? JSON.parse(String(init.body)) : undefined });
    const reply = replies[path]?.shift() ?? new Error(`no answer for ${path}`);

    return reply === "silent" ? untilAborted(init.signal) : settle(reply);
  }

  class NoUploads extends XMLHttpRequest {
    override send() {
      Object.defineProperty(this, "status", { value: 404 });
      this.dispatchEvent(new ProgressEvent("loadend"));
    }
  }
  vi.stubGlobal("XMLHttpRequest", NoUploads);
  vi.stubGlobal("fetch", vi.fn(answer));

  return { sent: (path: string) => calls.filter((call) => call.path === path) };
}

const settle = (reply: Response | Error | Promise<Response>) =>
  reply instanceof Error ? Promise.reject(reply) : Promise.resolve(reply);

function untilAborted(signal?: AbortSignal | null) {
  return new Promise<never>((_, reject) => {
    signal?.addEventListener("abort", () => reject(new Error("aborted")));
  });
}

/** The browser side of a passkey. `answer` false stands for a person who cancels. */
export function fakePasskeys(answer = true) {
  class Key {
    static parseRequestOptionsFromJSON = (options: unknown) => options;
    static parseCreationOptionsFromJSON = (options: unknown) => options;
    toJSON = () => "key";
  }

  const prompt = () => (answer ? Promise.resolve(new Key()) : Promise.reject(new Error("no")));
  vi.stubGlobal("PublicKeyCredential", Key);
  vi.stubGlobal("navigator", {
    userAgent: "iPhone",
    credentials: { get: prompt, create: prompt },
  });
}
