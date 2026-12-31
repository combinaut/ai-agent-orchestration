import { limited } from "#app/session/limited.ts";
import type { SessionInfo } from "#app/types/SessionInfo.ts";
import { ref } from "vue";

const CHECK_LIMIT_MS = 4_000;
const POST_LIMIT_MS = 10_000;
const ACTIVITY_PAUSE_MS = 30_000;
const TOKEN_IS_OLD = 410;

export type Phase = "checking" | "out" | "in";
export type Answer = "in" | "out" | "unreachable" | "dropped";

/** Follows what the Mac says about this browser. It never decides that someone is signed in. */
export class Session {
  readonly phase = ref<Phase>("checking");
  readonly unreachable = ref(false);
  /** The Mac has answered "signed in" since the page came into view. */
  readonly isConfirmed = ref(false);
  /** The answer of a session check can replace the cookie of a sign-in beside it. */
  readonly isChecking = ref(false);
  private readonly clearData: () => void;
  private asking = false;
  private away = false;
  private csrf = "";
  private running?: AbortController;
  private timer?: ReturnType<typeof setTimeout>;
  private endsAt = Infinity;
  /** The latest wall time that is known to be in the past. */
  private seenAt = -Infinity;
  private visit = 0;
  private lastActivity = -Infinity;
  private generation = 0;

  constructor(clearData: () => void) {
    this.clearData = clearData;
  }

  /** Only the newest check counts, and none that began before a lock-out. */
  async check(): Promise<Answer> {
    this.stopCheck();
    const control = new AbortController();
    this.running = control;
    this.isChecking.value = true;
    const info = await readInfo(control);

    if (this.running !== control) {
      return "dropped";
    }

    this.running = undefined;
    this.isChecking.value = false;
    this.unreachable.value = !info;

    return info ? this.follow(info) : this.stayUnknown();
  }

  stopCheck() {
    this.running?.abort();
    this.running = undefined;
    this.isChecking.value = false;
  }

  /** Clears everything first, then asks for a token to sign in with. */
  lock() {
    this.clear();
    void this.check();
  }

  /** The page is out of view. What it shows stays until the time left is over. */
  leave() {
    this.away = true;
    this.visit += 1;
    this.isConfirmed.value = false;
    this.seenAt = Math.max(this.seenAt, Date.now());
    this.stopCheck();
    clearTimeout(this.timer);
  }

  /** The page is in view again. Timers stand still while a phone sleeps, so wall time decides. */
  arrive(): Promise<Answer> | undefined {
    this.away = false;

    if (this.isOver()) {
      this.clear();
    }

    this.startTimer();

    return this.asking ? undefined : this.check();
  }

  /** A check beside a sign-in could replace its new cookie, and a passkey prompt can hide the page. */
  async alone(action: () => Promise<void>) {
    this.asking = true;

    try {
      await action();
    } finally {
      this.asking = false;
    }
  }

  /** Gets a new token once when the Mac calls the token old. */
  async post(path: string, body: unknown): Promise<Response> {
    const { visit } = this;
    const response = await this.send(path, body);

    if (response.status !== TOKEN_IS_OLD || (visit !== this.visit && !this.asking)) {
      return response;
    }

    const before = this.phase.value;

    return (await this.check()) === before ? this.send(path, body) : response;
  }

  /** Tells the Mac about a tap of a person on a button or link. */
  async tapped(event: Event) {
    const target = event.target instanceof Element && event.target.closest("button, a");
    const due = Date.now() - this.lastActivity >= ACTIVITY_PAUSE_MS;

    if (!event.isTrusted || !target || !due || this.phase.value !== "in") {
      return;
    }

    this.lastActivity = Date.now();
    await this.sendActivity();
  }

  private async sendActivity() {
    const { generation, visit } = this;
    const response = await this.post("/api/activity", null).catch(() => undefined);

    if (generation !== this.generation) {
      return;
    }

    if (response?.status === 401) {
      this.lock();
    } else if (response?.status === 200 && visit === this.visit) {
      this.keepFor(Number(await response.text()));
    }
  }

  private send(path: string, body: unknown) {
    return limited(path, {
      limit: POST_LIMIT_MS,
      method: "POST",
      headers: { "Content-Type": "application/json", "X-CSRF": this.csrf },
      body: JSON.stringify(body),
    });
  }

  private follow(info: SessionInfo): Answer {
    if (!info.signed_in) {
      this.clear();
    }

    this.csrf = info.csrf;

    if (!info.signed_in) {
      return "out";
    }

    this.keepFor(info.seconds_left);
    this.phase.value = "in";
    this.isConfirmed.value = !this.away;

    return "in";
  }

  private stayUnknown(): Answer {
    if (this.phase.value === "checking") {
      this.phase.value = "out";
    }

    return "unreachable";
  }

  /** A clock that went backwards cannot tell the time left. */
  private isOver() {
    const now = Date.now();

    return this.endsAt !== Infinity && (now >= this.endsAt || now < this.seenAt);
  }

  private keepFor(seconds: number) {
    this.seenAt = Date.now();
    this.endsAt = this.seenAt + (seconds + 1) * 1_000;
    this.startTimer();
  }

  private startTimer() {
    clearTimeout(this.timer);

    if (!this.away && this.endsAt !== Infinity) {
      this.timer = setTimeout(() => this.lock(), this.endsAt - Date.now());
    }
  }

  private clear() {
    this.generation += 1;
    this.stopCheck();
    clearTimeout(this.timer);
    this.endsAt = Infinity;
    this.seenAt = -Infinity;
    this.isConfirmed.value = false;
    this.lastActivity = -Infinity;
    this.csrf = "";
    this.phase.value = "out";
    this.clearData();
  }
}

async function readInfo(control: AbortController): Promise<SessionInfo | undefined> {
  try {
    const response = await limited("/api/session", { limit: CHECK_LIMIT_MS, control });

    return response.ok ? await response.json() : undefined;
  } catch {
    return undefined;
  }
}
