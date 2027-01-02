import { limited } from "#app/session/limited.ts";
import type { SessionInfo } from "#app/types/SessionInfo.ts";
import { ref } from "vue";

const CHECK_LIMIT_MS = 4_000;
const POST_LIMIT_MS = 10_000;
const REPORT_PAUSE_MS = 60_000;
/** A browser timer cannot hold 30 days. */
const TIMER_LIMIT_MS = 3_600_000;
const TOKEN_IS_OLD = 410;

interface Hooks {
  /** Takes all data out of view. */
  clear: () => void;
  /** Drops what waits for the same device to sign in again. */
  forget: () => void;
}

export type Phase = "checking" | "out" | "in";
export type Answer = "in" | "out" | "unreachable" | "dropped";

/** Follows what the Mac says about this browser. It never decides that someone is signed in. */
export class Session {
  readonly phase = ref<Phase>("checking");
  readonly unreachable = ref(false);
  /** The Mac has answered "signed in" since the page came into view. */
  readonly isConfirmed = ref(false);
  /** The page is out of view. */
  readonly isAway = ref(false);
  /** The answer of a session check can replace the cookie of a sign-in beside it. */
  readonly isChecking = ref(false);
  private readonly hooks: Hooks;
  private asking = false;
  private csrf = "";
  /** What the Mac called the last sign-in. It changes with a sign-out. */
  private device: string | null = null;
  private running?: AbortController;
  private timer?: ReturnType<typeof setTimeout>;
  private endsAt = Infinity;
  /** The latest wall time that is known to be in the past. */
  private seenAt = -Infinity;
  private visit = 0;
  private usedAt = -Infinity;
  private reportedAt = -Infinity;
  private reportTimer?: ReturnType<typeof setTimeout>;
  private generation = 0;

  constructor(hooks: Hooks) {
    this.hooks = hooks;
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

  /** Nobody comes back for what this page showed. */
  end() {
    this.forget();
    this.lock();
  }

  forget() {
    this.device = null;
    this.hooks.forget();
  }

  /** The page is out of view. What it shows stays, and a return after the time left clears it. */
  leave() {
    this.isAway.value = true;
    this.visit += 1;
    this.isConfirmed.value = false;
    this.seenAt = Math.max(this.seenAt, Date.now());
    this.stopCheck();
    this.stopReport();
    clearTimeout(this.timer);
  }

  /** The page is in view again. Timers stand still while a phone sleeps, so wall time decides. */
  async arrive(): Promise<Answer | undefined> {
    this.isAway.value = false;

    if (this.isOver()) {
      this.clear();
    }

    this.startTimer();

    if (this.asking) {
      return undefined;
    }

    const answer = await this.check();

    if (answer !== "dropped") {
      this.used();
    }

    return answer;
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

  /** Gets a new token once when the Mac calls the token old, for the session that asked. */
  async post(path: string, body: unknown): Promise<Response> {
    const { generation, visit } = this;
    const response = await this.send(path, body);

    if (
      response.status !== TOKEN_IS_OLD ||
      generation !== this.generation ||
      (visit !== this.visit && !this.asking)
    ) {
      return response;
    }

    const before = this.phase.value;

    return (await this.check()) === before ? this.send(path, body) : response;
  }

  /** Ends only the session that it began in. */
  async signOut() {
    const { generation } = this;
    const response = await this.post("/signout", null);

    if (generation !== this.generation) {
      return;
    }

    if (!response.ok) {
      throw new Error("refused");
    }

    this.end();
  }

  /** A person uses the page. The Mac hears of it now, or when the pause since the last report is over. */
  used() {
    if (this.phase.value === "in" && !this.isAway.value) {
      this.usedAt = Date.now();
      this.planReport();
    }
  }

  private planReport() {
    if (this.reportTimer !== undefined) {
      return;
    }

    const wait = this.reportedAt + REPORT_PAUSE_MS - Date.now();

    if (wait > 0) {
      this.reportTimer = setTimeout(() => void this.report(), Math.min(wait, REPORT_PAUSE_MS));
    } else {
      void this.report();
    }
  }

  private async report() {
    this.stopReport();
    this.reportedAt = Date.now();
    const { generation, visit } = this;
    const ago = Math.max(0, Math.floor((this.reportedAt - this.usedAt) / 1_000));
    const response = await this.post("/api/activity", ago).catch(() => undefined);

    if (generation !== this.generation || visit !== this.visit) {
      return;
    }

    if (response?.status === 200) {
      this.keepFor(Number(await response.text()));
    } else {
      this.planReport();
    }
  }

  private stopReport() {
    clearTimeout(this.reportTimer);
    this.reportTimer = undefined;
  }

  /** A 401 locks the page only while the session that asked is still the present one. */
  private async send(path: string, body: unknown) {
    const { generation, csrf } = this;
    const response = await limited(path, {
      limit: POST_LIMIT_MS,
      method: "POST",
      headers: { "Content-Type": "application/json", "X-CSRF": csrf },
      body: JSON.stringify(body),
    });

    if (response.status === 401 && generation === this.generation && csrf === this.csrf) {
      this.lock();
    }

    return response;
  }

  private follow(info: SessionInfo): Answer {
    if (info.signed_in && info.device !== this.device) {
      const wasIn = this.phase.value === "in";

      if (wasIn) {
        this.lock();
      }

      this.forget();
      this.device = info.device;

      if (wasIn) {
        this.phase.value = "checking";

        return "dropped";
      }
    }

    if (!info.signed_in) {
      this.clear();
    }

    this.csrf = info.csrf;

    if (!info.signed_in) {
      return "out";
    }

    this.keepFor(info.seconds_left);
    this.phase.value = "in";
    this.isConfirmed.value = !this.isAway.value;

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

    if (!this.isAway.value && this.endsAt !== Infinity) {
      const left = this.endsAt - Date.now();
      this.timer = setTimeout(() => this.onTimer(), Math.min(left, TIMER_LIMIT_MS));
    }
  }

  private onTimer() {
    if (this.isOver()) {
      this.lock();
    } else {
      this.startTimer();
    }
  }

  private clear() {
    this.generation += 1;
    this.stopCheck();
    this.stopReport();
    clearTimeout(this.timer);
    this.endsAt = Infinity;
    this.seenAt = -Infinity;
    this.isConfirmed.value = false;
    this.usedAt = -Infinity;
    this.reportedAt = -Infinity;
    this.csrf = "";
    this.phase.value = "out";
    this.hooks.clear();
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
