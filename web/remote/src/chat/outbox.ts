import { Uploads } from "#app/chat/Uploads.ts";
import type { Access } from "#app/chat/upload.ts";
import {
  alone,
  type Draft,
  FRESH,
  holdQuestions,
  LIMITS,
  type Message,
  own,
  questionsHeldFor,
  Shelf,
} from "#app/chat/draft.ts";
import type { ChatSend } from "#app/types/ChatSend.ts";
import type { ChatSent } from "#app/types/ChatSent.ts";
import { ref } from "vue";

const RETRY_AFTER_MS = [1_000, 4_000];
const STATUS_MS = 3_000;
/** The Mac keeps 1,000 ids, and its 8 devices send at most 96 a minute. */
const KNOWN_MS = 600_000;
const LONGEST_WAIT_MS = 300_000;

/** The open stream and the last choice of an agent. */
export type Address = Pick<ChatSend, "lease" | "epoch">;

interface Hooks extends Access {
  post: (path: string, body: unknown) => Promise<Response | undefined>;
  /** Where a message to this seat goes now. None while its chat is not live. */
  address: (seat: string) => Address | undefined;
}

/** A live chat. It has one send and one question on the way at most. */
interface Visit {
  seat: string;
  /** Gives the seat to another tab. */
  end: AbortController;
  /** One tab at a time sends and asks for a seat. */
  isOwner: boolean;
  /** The message on its way. */
  sending?: string | undefined;
  isAsking: boolean;
  sendTimer?: ReturnType<typeof setTimeout>;
  askTimer?: ReturnType<typeof setTimeout> | undefined;
}

interface Leaving extends Draft {
  /** New words of this tab stand in its place. */
  isReplaced: boolean;
  /** A sign-out has cleared it. */
  isForgotten: boolean;
}

export const CANNOT_SEND = "This agent can't get messages from this app yet.";

/** These answers give the words back to the field. */
const REFUSED: Record<number, string> = {
  413: "Too long",
  422: "Not sent",
  424: CANNOT_SEND,
};

function copyDraft(draft: Draft) {
  return draft.files
    ? { ...draft, files: draft.files.map((item) => Object.assign({}, item)) }
    : draft;
}

function sameDraft(now: Draft | undefined, draft: Draft) {
  return (
    now?.id === draft.id &&
    now.text === draft.text &&
    JSON.stringify(now.files) === JSON.stringify(draft.files)
  );
}

function updateWords(draft: Draft | undefined, leaving: Leaving | undefined, text: string) {
  if (!draft?.files?.length || draft.id === leaving?.id) {
    return false;
  }
  draft.text = text;
  return true;
}

const missingOf = async (response?: Response) =>
  response?.status === 409 ? (await read<{ missing: string[] }>(response))?.missing : undefined;

function markMissing(files: NonNullable<Draft["files"]>, missing: string[]) {
  for (const item of files) {
    if (missing.includes(item.id)) {
      Object.assign(item, { ready: false, issue: "File missing" });
    }
  }
}

const sizeOf = (text: string) => new TextEncoder().encode(text).length;
/** Only the Mac can say where this message is. */
const isOpen = ({ state, at }: Message) => state === "sent" || (state === "sending" && at !== 0);
const archived = (m: Message) => m.state === "read";
const isKnown = (at: number) => Math.abs(Date.now() - at) < KNOWN_MS;

/**
 * Turns drafts into messages and brings them to the Mac.
 * A message goes out only while the Mac cannot have it. After an unclear answer the Mac is asked first.
 */
export class Outbox {
  /** Why the words of a seat are back in its field. */
  readonly uploads: Uploads;
  readonly notices = ref<Record<string, string>>({});
  private readonly shelf = new Shelf(
    () => {
      this.uploads.sync();
      this.deliver();

      if (this.visit?.askTimer === undefined) {
        this.planAsk(STATUS_MS);
      }
    },
    () => {
      if (this.leaving.value) {
        this.leaving.value.isForgotten = true;
      }
    },
  );
  readonly kept = this.shelf.kept;
  readonly isFull = this.shelf.isFull;
  private readonly hooks: Hooks;
  private visit?: Visit | undefined;
  /** The draft that waits for the lock. New words stay in the field until it is through. */
  private readonly leaving = ref<Leaving>();

  constructor(hooks: Hooks) {
    this.hooks = hooks;
    this.uploads = new Uploads(this.shelf, hooks);
  }

  draftOf(seat: string) {
    const draft = this.kept.value.drafts[seat];

    return draft && draft.id !== this.leaving.value?.id ? draft.text : "";
  }

  write(seat: string, text: string) {
    delete this.notices.value[seat];
    this.shelf.change(({ drafts }) => {
      if (this.leaving.value && drafts[seat]?.id === this.leaving.value.id) {
        this.leaving.value.isReplaced = true;
      }

      if (updateWords(drafts[seat], this.leaving.value, text)) {
        return;
      }
      delete drafts[seat];

      if (text !== "") {
        drafts[seat] = { id: crypto.randomUUID(), text };
      }

      for (const oldest of Object.keys(drafts).slice(0, -LIMITS.drafts)) {
        delete drafts[oldest];
      }
    });
  }

  /** The agent of this seat gets messages now. */
  reach(seat: string) {
    if (this.notices.value[seat] === CANNOT_SEND) {
      delete this.notices.value[seat];
    }
  }

  /** Turns the draft on the page into a message. Returns false when it stays a draft. */
  async send(seat: string, after?: string): Promise<boolean> {
    const draft = this.kept.value.drafts[seat];

    if (
      !draft ||
      this.leaving.value ||
      draft.files?.some((item) => !item.ready) ||
      !this.fits(seat, draft.text.trim(), !!draft.files?.length)
    ) {
      return false;
    }

    const snapshot = copyDraft(draft);
    this.leaving.value = { ...snapshot, isReplaced: false, isForgotten: false };
    const isSent = await alone(
      () => !this.leaving.value?.isForgotten && this.enter(seat, snapshot, after),
    ).finally(() => {
      this.leaving.value = undefined;
    });
    this.deliver();

    return isSent;
  }

  private fits(seat: string, text: string, hasFiles: boolean) {
    if (sizeOf(text) > LIMITS.bytes) {
      this.notices.value[seat] = "Too long";
    } else {
      return text !== "" || hasFiles;
    }

    return false;
  }

  /** Returns false when another tab has sent or changed the draft, or has taken the last room. */
  private enter(seat: string, draft: Draft, after?: string) {
    this.shelf.refresh();
    const { id, text } = draft;
    const { drafts, messages } = this.kept.value;
    const isInField = sameDraft(drafts[seat], draft);

    if (!isInField && !this.leaving.value?.isReplaced) {
      return false;
    }

    if (!messages.some((one) => one.id === id) && !this.makeRoom()) {
      this.putBack(seat, isInField ? undefined : draft, "Too many messages wait");

      return false;
    }

    this.shelf.change((kept) => {
      if (kept.drafts[seat]?.id === id) {
        delete kept.drafts[seat];
        delete this.notices.value[seat];
      }

      if (!kept.messages.some((one) => one.id === id)) {
        const place = after === undefined ? {} : { after };
        kept.messages.push({ ...draft, seat, text: text.trim(), ...place, ...FRESH });
      }
    });

    return true;
  }

  sendAgain(id: string) {
    this.edit(id, (message) => {
      const { state, waits, why } = message;

      if (state !== "not_sent" && state !== "unknown" && waits !== "late") {
        return;
      }

      // The Mac has closed this id for good.
      if (why !== null) {
        message.id = crypto.randomUUID();
      }

      Object.assign(message, FRESH, { again: state === "sent" });
    });
    this.deliver();
  }

  /** The chat of this seat is live, so its messages can go and their states can be asked for. */
  resume(seat: string) {
    this.pause(seat);
    const visit: Visit = { seat, end: new AbortController(), isOwner: false, isAsking: false };
    this.visit = visit;
    void this.uploads.resume(seat);
    void own(seat, visit.end.signal, () => {
      visit.isOwner = true;
      this.deliver();
      this.planAsk(0);
    });
  }

  /** What is on its way still gets its answer. */
  pause(openSeat?: string) {
    this.uploads.pause(openSeat);
    clearTimeout(this.visit?.sendTimer);
    clearTimeout(this.visit?.askTimer);
    this.visit?.end.abort();
    this.visit = undefined;
  }

  /** Reads again what the phone keeps. After a sign-out that is nothing. */
  reload() {
    this.pause();
    this.shelf.refresh();
    this.notices.value = {};
  }

  /** Sends the first message of the live seat, unless the Mac may have it. */
  private deliver() {
    // Another tab can have the answer.
    this.shelf.refresh();
    const { visit } = this;
    const address = visit && this.hooks.address(visit.seat);
    const message = visit && this.nextUp(visit);

    if (!visit || !address || !message) {
      return;
    }

    clearTimeout(visit.sendTimer);
    const wait = message.next - Date.now();

    if (wait > 0 && wait <= LONGEST_WAIT_MS) {
      visit.sendTimer = setTimeout(() => this.deliver(), wait);
    } else {
      void this.post(visit, address, message);
    }
  }

  private async post(visit: Visit, address: Address, { id, text, again, tries, files }: Message) {
    const at = Date.now();
    visit.sending = id;
    this.edit(id, (one) => Object.assign(one, { at, tries: one.tries + 1 }));
    const body: ChatSend = {
      ...address,
      id,
      text,
      again,
      ...(files ? { files: files.map((item) => item.id) } : {}),
    };
    const response = await this.hooks.post("/api/chat/send", body);
    const isSettled = (await this.isTaken(id, response)) || (await this.isRefused(id, response));
    let askAfter = STATUS_MS;

    const missing = await missingOf(response);
    if (missing) {
      this.giveBack(id, "A file is missing", missing);
    } else if (response?.status === 409) {
      // The Mac checks the choice only for an id that it does not know.
      this.edit(id, (one) => miss(one, one));
      this.stepBack(visit, RETRY_AFTER_MS[tries] ?? STATUS_MS);
    } else if (!isSettled) {
      askAfter = this.doubt(id, at, waitOf(response));
    }

    visit.sending = undefined;
    this.deliver();
    this.planAsk(askAfter);
  }

  /** Another tab can have a newer choice. */
  private stepBack(visit: Visit, wait: number) {
    visit.end.abort();
    visit.isOwner = false;

    if (visit === this.visit) {
      clearTimeout(visit.askTimer);
      visit.sendTimer = setTimeout(() => this.resume(visit.seat), wait);
    }
  }

  /** The messages that this tab sends and asks for. */
  private ownMessages({ seat, isOwner, end }: Visit) {
    return this.kept.value.messages.filter(
      (one) =>
        one.seat === seat && (isOwner || (!end.signal.aborted && this.shelf.isOnlyHere(one.id))),
    );
  }

  private nextUp(visit: Visit) {
    const first = this.ownMessages(visit).find(({ state }) => state === "sending");

    return visit.sending === undefined && first?.at === 0 ? first : undefined;
  }

  private async isTaken(id: string, response?: Response) {
    const sent = response?.status === 200 ? await read<ChatSent>(response) : undefined;

    if (sent?.id !== id || sent.state === "unknown") {
      return false;
    }

    this.learn(sent);

    return true;
  }

  private async isRefused(id: string, response?: Response) {
    const status = response?.status ?? 0;
    const notice = status === 404 ? await this.whyMissing(id) : REFUSED[status];

    if (notice !== undefined) {
      this.giveBack(id, notice);
    }

    return notice !== undefined;
  }

  /** Both the agent and the route can be missing. None when the Mac does not tell. */
  private async whyMissing(id: string) {
    if (questionsHeldFor() > 0) {
      return undefined;
    }

    const { status } = await this.askMac([id]);

    return { 200: "This agent has ended", 404: "This Mac cannot take messages yet" }[status];
  }

  /** The Mac may have the message. Returns when to ask for it. */
  private doubt(id: string, at: number, asked?: number) {
    let wait = STATUS_MS;
    this.edit(id, (message) => {
      // Another tab can have the answer.
      if (message.state === "sending" || message.state === "not_sent") {
        wait = asked ?? RETRY_AFTER_MS[message.tries - 1] ?? STATUS_MS;
        Object.assign(message, { state: "sending", at, next: Date.now() + wait });
      }
    });

    return Math.min(wait, STATUS_MS);
  }

  private giveBack(id: string, notice: string, missing: string[] = []) {
    let back: Message | undefined;
    this.shelf.change(({ messages, drafts }) => {
      const at = messages.findIndex((one) => one.id === id && one.state === "sending");
      const message = messages[at];
      if (message?.files?.length && drafts[message.seat]) {
        message.state = "not_sent";
        message.at = 0;
        this.notices.value[message.seat] = notice;
        return;
      }
      back = at === -1 ? undefined : messages.splice(at, 1)[0];
    });

    if (back) {
      if (back.files) {
        markMissing(back.files, missing);
      }
      this.putBack(back.seat, back, notice);
    }
  }

  private putBack(seat: string, original: Draft | undefined, notice: string) {
    const text = original?.text ?? "";
    if (text !== "") {
      const draft = this.draftOf(seat);
      this.write(seat, draft === "" ? text : `${text}\n${draft}`);
    }

    if (original?.files) {
      const { id, files } = original;
      this.shelf.change(({ drafts }) => {
        drafts[seat] = { id, text: drafts[seat]?.text ?? text, files };
      });
    }
    this.notices.value[seat] = notice;
  }

  private planAsk(after: number) {
    const { visit } = this;

    if (!visit || visit.isAsking) {
      return;
    }

    clearTimeout(visit.askTimer);
    visit.askTimer = undefined;

    if (this.openFor(visit).length > 0) {
      const wait = Math.max(after, questionsHeldFor());
      visit.askTimer = setTimeout(() => void this.ask(visit), wait);
    }
  }

  private openFor(visit: Visit) {
    return this.ownMessages(visit).filter((one) => isOpen(one) && one.id !== visit.sending);
  }

  private async ask(visit: Visit) {
    const asked = this.openFor(visit).map(({ id, state, at }) => ({ id, state, at }));
    visit.askTimer = undefined;

    if (asked.length === 0 || questionsHeldFor() > 0) {
      this.planAsk(0);
      return;
    }

    visit.isAsking = true;
    const { status, rows } = await this.askMac(asked.map(({ id }) => id));
    visit.isAsking = false;

    for (const one of asked) {
      const row = rows.find(({ id }) => id === one.id);

      if (status === 404) {
        this.edit(one.id, (message) => isSame(message, one) && giveUp(message));
      } else if (row?.state === "unknown") {
        this.edit(one.id, (message) => miss(message, one));
      } else if (row) {
        this.learn(row);
      }
    }

    this.deliver();
    this.planAsk(STATUS_MS);
  }

  private async askMac(ids: string[]) {
    const response = await this.hooks.post("/api/chat/sent", { ids });
    const status = response?.status ?? 0;
    const rows = status === 200 ? await read<ChatSent[]>(response) : [];
    const wait = waitOf(response);

    if (wait !== undefined) {
      holdQuestions(wait);
    }

    return { status, rows: Array.isArray(rows) ? rows : [] };
  }

  private learn({ id, state, waits, why }: ChatSent) {
    this.shelf.change(({ messages }) => {
      const message = messages.find((m) => m.id === id);
      if (message) {
        Object.assign(message, { state, waits, why, again: false });
      }
      trimHistory(messages);
    });
  }

  private makeRoom() {
    this.shelf.change(({ messages }) => trimHistory(messages));
    return this.kept.value.messages.filter((m) => !archived(m)).length < LIMITS.messages;
  }

  private edit(id: string, work: (message: Message) => void) {
    this.shelf.change(({ messages }) => messages.filter((one) => one.id === id).forEach(work));
  }
}

type Asked = Pick<Message, "state" | "at">;

/** No newer answer has come. */
const isSame = (message: Message, asked: Asked) =>
  message.state === asked.state && message.at === asked.at;

/** Nobody can say where the message is, so the owner decides. */
const giveUp = (message: Message) =>
  Object.assign(message, { state: "unknown", waits: null, again: false, at: 0 });

/** The Mac does not know an open message. It never came, or the Mac has forgotten it. */
function miss(message: Message, asked: Asked) {
  if (!isSame(message, asked)) {
    return;
  }

  if (message.state === "sent" || message.again || !isKnown(message.at)) {
    giveUp(message);
  } else if (message.tries > RETRY_AFTER_MS.length) {
    message.state = "not_sent";
  }

  message.at = 0;
}

const read = <T>(response?: Response): Promise<T | undefined> =>
  response?.json().catch(() => undefined) ?? Promise.resolve(undefined);

/** How long the Mac asks to wait. */
function waitOf(response?: Response) {
  const seconds = Number(response?.headers.get("retry-after") ?? 0);

  return seconds > 0 ? Math.min(seconds * 1_000, LONGEST_WAIT_MS) : undefined;
}

function trimHistory(messages: Message[]) {
  const groups = Map.groupBy(messages.filter(archived), (m) => !!m.files?.length);
  for (const rows of groups.values()) {
    for (const row of rows.slice(0, -64)) {
      messages.splice(messages.indexOf(row), 1);
    }
  }
}
