import {
  keep,
  type Kept,
  KEY,
  LIMITS,
  type Message,
  readKept,
  storedText,
} from "#app/chat/draft.ts";
import type { ChatSend } from "#app/types/ChatSend.ts";
import type { ChatSent } from "#app/types/ChatSent.ts";
import { ref } from "vue";

const RETRY_AFTER_MS = [1_000, 4_000];
const STATUS_MS = 3_000;

/** The open stream and the last choice of an agent. */
export type Address = Pick<ChatSend, "lease" | "epoch">;

interface Hooks {
  post: (path: string, body: unknown) => Promise<Response | undefined>;
  /** Where a message to this seat goes now. None while its chat is not live. */
  address: (seat: string) => Address | undefined;
}

interface Answered {
  message: Message;
  address: Address;
  /** 0 stands for no answer. */
  status: number;
  sent?: ChatSent | undefined;
}

/** These answers give the words back to the field. */
const REFUSED: Record<number, string> = {
  404: "This agent has ended",
  413: "Too long",
  422: "Not sent",
  424: "Answer on the Mac",
};

const sizeOf = (text: string) => new TextEncoder().encode(text).length;
const isOpen = ({ state, isUnsure }: Message) => state === "sent" || isUnsure;

/**
 * Holds drafts and messages, and sends one message at a time under one id.
 * The storage is shared with the other tabs, so each change starts from what it holds.
 */
export class Outbox {
  readonly kept = ref<Kept>(readKept());
  /** Why the words of a seat are back in its field. */
  readonly notices = ref<Record<string, string>>({});
  private readonly hooks: Hooks;
  private generation = 0;
  /** The storage after the last change of this tab. */
  private stored = storedText();
  private isSending = false;
  private retries = 0;
  private retryTimer?: ReturnType<typeof setTimeout>;
  private statusTimer?: ReturnType<typeof setTimeout>;
  private seat?: string;

  constructor(hooks: Hooks) {
    this.hooks = hooks;
    addEventListener("storage", ({ key }) => {
      if (key === KEY || key === null) {
        this.kept.value = readKept();
        this.planStatus(STATUS_MS);
      }
    });
  }

  draftOf(seat: string) {
    return this.kept.value.drafts[seat] ?? "";
  }

  write(seat: string, text: string) {
    delete this.notices.value[seat];
    this.change(({ drafts }) => {
      delete drafts[seat];

      if (text !== "") {
        drafts[seat] = text;
      }

      for (const oldest of Object.keys(drafts).slice(0, -LIMITS.drafts)) {
        delete drafts[oldest];
      }
    });
  }

  /** Turns the draft into a message. Returns false when it stays a draft. */
  send(seat: string, after?: string): boolean {
    const text = this.draftOf(seat).trim();

    if (text === "") {
      return false;
    }

    if (sizeOf(text) > LIMITS.bytes) {
      this.notices.value[seat] = "Too long";
      return false;
    }

    if (!this.makeRoom()) {
      this.notices.value[seat] = "Too many messages wait";
      return false;
    }

    this.write(seat, "");
    this.change(({ messages }) =>
      messages.push({
        id: crypto.randomUUID(),
        seat,
        text,
        ...(after !== undefined && { after }),
        state: "sending",
        waits: null,
        why: null,
        again: false,
        isUnsure: false,
      }),
    );
    void this.flush();

    return true;
  }

  sendAgain(id: string) {
    this.edit(id, (message) => {
      if (message.state !== "not_sent" && message.waits !== "late") {
        return;
      }

      // The Mac has closed this id for good.
      if (message.why !== null) {
        message.id = crypto.randomUUID();
      }

      message.again = message.state === "sent";
      Object.assign(message, { state: "sending", waits: null, why: null, isUnsure: false });
    });
    void this.flush();
  }

  /** The chat of this seat is live, so its messages can go and their states can be asked for. */
  resume(seat: string) {
    this.seat = seat;
    void this.flush();
    this.planStatus(0);
  }

  pause() {
    this.seat = undefined;
    this.retries = 0;
    clearTimeout(this.retryTimer);
    this.retryTimer = undefined;
    clearTimeout(this.statusTimer);
  }

  /** Reads again what the phone keeps. After a sign-out that is nothing. */
  reload() {
    this.generation += 1;
    this.pause();
    this.isSending = false;
    this.kept.value = readKept();
    this.notices.value = {};
  }

  private async flush() {
    const { generation } = this;
    const next = this.nextUp();

    if (!next || this.isSending || this.retryTimer !== undefined) {
      return;
    }

    this.isSending = true;
    const { id, text, again } = next.message;
    const body: ChatSend = { ...next.address, id, text, again };
    const answer = await readSent(await this.hooks.post("/api/chat/send", body));

    if (generation === this.generation) {
      this.isSending = false;
      this.answered({ ...next, ...answer });
    }
  }

  private nextUp() {
    const { seat } = this;
    const address = seat === undefined ? undefined : this.hooks.address(seat);
    const message = this.kept.value.messages.find(
      (one) => one.seat === seat && one.state === "sending",
    );

    return address && message ? { message, address } : undefined;
  }

  private answered({ message, address, status, sent }: Answered) {
    const refused = REFUSED[status];

    if (sent?.id === message.id && sent.state !== "unknown") {
      this.take(sent);
      this.planStatus(STATUS_MS);
    } else if (refused !== undefined) {
      this.giveBack(message, refused);
    } else if (status !== 409 || this.isSame(address)) {
      this.retry(message, status);
      return;
    }

    this.retries = 0;
    void this.flush();
  }

  private isSame({ lease, epoch }: Address) {
    const now = this.seat === undefined ? undefined : this.hooks.address(this.seat);

    return !now || (now.lease === lease && now.epoch === epoch);
  }

  private retry(message: Message, status: number) {
    // A closed chat sends the same id when it is live again.
    if (this.seat !== message.seat || !this.hooks.address(message.seat)) {
      return;
    }

    const after = RETRY_AFTER_MS[this.retries];

    if (after === undefined) {
      this.retries = 0;
      const isUnsure = status === 0 || status === 200;
      this.edit(message.id, (one) => {
        // Another tab can have the answer.
        if (one.state === "sending") {
          Object.assign(one, { state: "not_sent", isUnsure });
        }
      });
      this.planStatus(STATUS_MS);
      void this.flush();
      return;
    }

    this.retries += 1;
    this.retryTimer = setTimeout(() => {
      this.retryTimer = undefined;
      void this.flush();
    }, after);
  }

  private giveBack({ id, seat, text }: Message, notice: string) {
    let isMine = false;
    this.change(({ messages }) => {
      const at = messages.findIndex((one) => one.id === id && one.state === "sending");
      isMine = at !== -1 && messages.splice(at, 1).length > 0;
    });

    if (!isMine) {
      return;
    }

    const draft = this.draftOf(seat);
    this.write(seat, draft === "" ? text : `${text}\n${draft}`);
    this.notices.value[seat] = notice;
  }

  private planStatus(after: number) {
    clearTimeout(this.statusTimer);

    if (this.seat !== undefined && this.kept.value.messages.some(isOpen)) {
      this.statusTimer = setTimeout(() => void this.askStatus(), after);
    }
  }

  private async askStatus() {
    const { generation } = this;
    const ids = this.kept.value.messages.filter(isOpen).map(({ id }) => id);
    const response = await this.hooks.post("/api/chat/sent", { ids });
    const list: unknown = response?.status === 200 ? await response.json().catch(() => []) : [];

    if (generation !== this.generation) {
      return;
    }

    for (const sent of Array.isArray(list) ? (list as ChatSent[]) : []) {
      if (this.kept.value.messages.some((one) => one.id === sent.id && isOpen(one))) {
        this.take(sent);
      }
    }

    void this.flush();
    this.planStatus(STATUS_MS);
  }

  private take({ id, state, waits, why }: ChatSent) {
    this.edit(id, (message) => {
      if (state !== "unknown") {
        Object.assign(message, { state, waits, why, again: false });
      } else if (message.state === "sent") {
        message.state = "sending";
        message.waits = null;
      }

      message.isUnsure = false;
    });
  }

  /** A message that was read leaves first, and one that waits never. */
  private makeRoom() {
    this.change(({ messages }) => {
      const read = messages.findIndex(({ state }) => state === "read");

      if (messages.length >= LIMITS.messages && read !== -1) {
        messages.splice(read, 1);
      }
    });

    return this.kept.value.messages.length < LIMITS.messages;
  }

  private edit(id: string, work: (message: Message) => void) {
    this.change(({ messages }) => messages.filter((one) => one.id === id).forEach(work));
  }

  private change(work: (kept: Kept) => void) {
    const now = this.stored === undefined ? undefined : storedText();

    // The same words in a new object would draw the whole page again.
    if (now !== undefined && now !== this.stored) {
      this.kept.value = readKept();
    }

    work(this.kept.value);
    this.stored = keep(this.kept.value);
  }
}

async function readSent(response?: Response) {
  const status = response?.status ?? 0;
  const sent: ChatSent | undefined =
    status === 200 ? await response?.json().catch(() => undefined) : undefined;

  return { status, sent };
}
