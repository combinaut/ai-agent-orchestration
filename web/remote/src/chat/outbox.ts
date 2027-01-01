import { keep, type Kept, LIMITS, type Message, readKept } from "#app/chat/draft.ts";
import type { ChatSend } from "#app/types/ChatSend.ts";
import type { ChatSent } from "#app/types/ChatSent.ts";
import { ref } from "vue";

const RETRY_AFTER_MS = [1_000, 4_000];
const STATUS_MS = 3_000;

/** The open stream and the last choice of an agent. */
export type Address = Pick<ChatSend, "lease" | "epoch">;

interface Hooks {
  post: (path: string, body: unknown) => Promise<Response | undefined>;
  /** Where a message to this agent goes now. None while its chat is not live. */
  address: (agent: string) => Address | undefined;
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

/** Holds drafts and messages, and sends one message at a time under one id. */
export class Outbox {
  readonly kept = ref<Kept>(readKept());
  /** Why the words of an agent are back in its field. */
  readonly notices = ref<Record<string, string>>({});
  private readonly hooks: Hooks;
  private generation = 0;
  private isSending = false;
  private retries = 0;
  private retryTimer?: ReturnType<typeof setTimeout>;
  private statusTimer?: ReturnType<typeof setTimeout>;
  private agent?: string;

  constructor(hooks: Hooks) {
    this.hooks = hooks;
  }

  draftOf(agent: string) {
    return this.kept.value.drafts[agent] ?? "";
  }

  write(agent: string, text: string) {
    const { drafts } = this.kept.value;
    delete this.notices.value[agent];
    delete drafts[agent];

    if (text !== "") {
      drafts[agent] = text;
    }

    for (const oldest of Object.keys(drafts).slice(0, -LIMITS.drafts)) {
      delete drafts[oldest];
    }

    this.save();
  }

  /** Turns the draft into a message. Returns false when it stays a draft. */
  send(agent: string, after?: string): boolean {
    const text = this.draftOf(agent).trim();

    if (text === "") {
      return false;
    }

    if (sizeOf(text) > LIMITS.bytes) {
      this.notices.value[agent] = "Too long";
      return false;
    }

    if (!this.makeRoom()) {
      this.notices.value[agent] = "Too many messages wait";
      return false;
    }

    this.write(agent, "");
    this.kept.value.messages.push({
      id: crypto.randomUUID(),
      agent,
      text,
      ...(after !== undefined && { after }),
      state: "sending",
      waits: null,
      why: null,
      again: false,
      isUnsure: false,
    });
    this.save();
    void this.flush();

    return true;
  }

  sendAgain(id: string) {
    const message = this.find(id);

    if (!message || (message.state !== "not_sent" && message.waits !== "late")) {
      return;
    }

    // The Mac has closed this id for good.
    if (message.why !== null) {
      message.id = crypto.randomUUID();
    }

    message.again = message.state === "sent";
    Object.assign(message, { state: "sending", waits: null, why: null, isUnsure: false });
    this.save();
    void this.flush();
  }

  /** The chat of this agent is live, so its messages can go and their states can be asked for. */
  resume(agent: string) {
    this.agent = agent;
    void this.flush();
    this.planStatus(0);
  }

  pause() {
    this.agent = undefined;
    this.retries = 0;
    clearTimeout(this.retryTimer);
    this.retryTimer = undefined;
    clearTimeout(this.statusTimer);
  }

  /** The same agent goes on under another id. */
  move(from: string, to: string) {
    const { drafts, messages } = this.kept.value;
    const draft = drafts[from];

    if (draft !== undefined) {
      delete drafts[from];
      drafts[to] ??= draft;
    }

    for (const message of messages.filter(({ agent }) => agent === from)) {
      message.agent = to;
    }

    this.save();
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
    const { agent } = this;
    const address = agent === undefined ? undefined : this.hooks.address(agent);
    const message = this.kept.value.messages.find(
      (one) => one.agent === agent && one.state === "sending",
    );

    return address && message ? { message, address } : undefined;
  }

  private answered({ message, address, status, sent }: Answered) {
    const refused = REFUSED[status];

    if (sent?.id === message.id && sent.state !== "unknown") {
      this.take(message, sent);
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
    const now = this.agent === undefined ? undefined : this.hooks.address(this.agent);

    return !now || (now.lease === lease && now.epoch === epoch);
  }

  private retry(message: Message, status: number) {
    // A closed chat sends the same id when it is live again.
    if (this.agent !== message.agent || !this.hooks.address(message.agent)) {
      return;
    }

    const after = RETRY_AFTER_MS[this.retries];

    if (after === undefined) {
      this.retries = 0;
      message.state = "not_sent";
      message.isUnsure = status === 0 || status === 200;
      this.save();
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

  private giveBack({ id, agent, text }: Message, notice: string) {
    const { messages } = this.kept.value;
    messages.splice(
      messages.findIndex((message) => message.id === id),
      1,
    );
    const draft = this.draftOf(agent);
    this.write(agent, draft === "" ? text : `${text}\n${draft}`);
    this.notices.value[agent] = notice;
  }

  private planStatus(after: number) {
    clearTimeout(this.statusTimer);

    if (this.agent !== undefined && this.kept.value.messages.some(isOpen)) {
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
      const message = this.find(sent.id);

      if (message && isOpen(message)) {
        this.take(message, sent);
      }
    }

    void this.flush();
    this.planStatus(STATUS_MS);
  }

  private take(message: Message, { state, waits, why }: ChatSent) {
    if (state !== "unknown") {
      Object.assign(message, { state, waits, why, again: false });
    } else if (message.state === "sent") {
      message.state = "sending";
      message.waits = null;
    }

    message.isUnsure = false;
    this.save();
  }

  /** A message that was read leaves first, and one that waits never. */
  private makeRoom() {
    const { messages } = this.kept.value;

    if (messages.length < LIMITS.messages) {
      return true;
    }

    const read = messages.findIndex(({ state }) => state === "read");

    if (read !== -1) {
      messages.splice(read, 1);
    }

    return read !== -1;
  }

  private find(id: string) {
    return this.kept.value.messages.find((message) => message.id === id);
  }

  private save() {
    keep(this.kept.value);
  }
}

async function readSent(response?: Response) {
  const status = response?.status ?? 0;
  const sent: ChatSent | undefined =
    status === 200 ? await response?.json().catch(() => undefined) : undefined;

  return { status, sent };
}
