import type { ChatSelection } from "#app/types/ChatSelection.ts";
import type { ChatSend } from "#app/types/ChatSend.ts";
import type { ChatSent } from "#app/types/ChatSent.ts";
import type { ServerResponse } from "node:http";
import { text } from "node:stream/consumers";

type WithFiles = ChatSend & { files?: string[] };
const FIELDS = "again,epoch,id,lease,text";
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const WAITING_PER_ROLE = 4;

/** The inbox of the fake Mac. A test changes a row, or names the next answers. */
export class SaySide {
  readonly rows = new Map<string, ChatSent>();
  readonly sends: ChatSend[] = [];
  /** "lost" stores the row and cuts the reply. */
  readonly next: (number | "lost")[] = [];
  /** A Mac without the two routes answers 404 to both. */
  hasRoutes = true;
  /** The next send waits for this. */
  hold?: Promise<void> | undefined;
  private readonly texts = new Map<string, string>();

  set(id: string, more: Partial<ChatSent>) {
    this.rows.set(id, { id, state: "sent", waits: "wake", why: null, at_utc: 1, ...more });
  }

  async answer(response: ServerResponse, address?: ChatSelection) {
    const body = JSON.parse(await text(response.req));

    if (!this.hasRoutes) {
      response.writeHead(404).end();
      return;
    }

    if (response.req.url === "/api/chat/sent") {
      const unknown = { state: "unknown", waits: null, why: null, at_utc: 0 };
      response.end(
        JSON.stringify(body.ids.map((id: string) => this.rows.get(id) ?? { id, ...unknown })),
      );
      return;
    }

    this.sends.push(body);
    const forced = this.next.shift();
    const { hold } = this;
    this.hold = undefined;
    await hold;
    const code = typeof forced === "number" ? forced : this.take(body, address);

    if (forced === "lost") {
      response.destroy();
    } else {
      const later = { "retry-after": "60" };
      response.writeHead(code, code === 429 ? later : {});
      response.end(code === 200 ? JSON.stringify(this.rows.get(body.id)) : "");
    }
  }

  private take(send: WithFiles, address?: ChatSelection) {
    const fields = send.files ? "again,epoch,files,id,lease,text" : FIELDS;
    if (Object.keys(send).toSorted().join() !== fields || !isValid(send)) {
      return 422;
    }

    return this.rows.has(send.id) ? this.repeat(send) : this.store(send, address);
  }

  private repeat({ id, text: words, again }: ChatSend) {
    if (this.texts.get(id) !== words) {
      return 422;
    }

    if (again && this.rows.get(id)?.state === "sent") {
      this.set(id, {});
    }

    return 200;
  }

  private store({ id, text: words, lease, epoch }: ChatSend, address?: ChatSelection) {
    if (address === undefined || address.lease !== lease || address.epoch !== epoch) {
      return 409;
    }

    const waiting = [...this.rows.values()].filter(({ state }) => state === "sent");

    if (waiting.length >= WAITING_PER_ROLE) {
      return 429;
    }

    this.texts.set(id, words);
    this.set(id, {});

    return 200;
  }
}

const isValid = ({ id, text: words, files }: WithFiles) =>
  UUID.test(id) && (words.trim() !== "" || !!files?.length) && Buffer.byteLength(words) <= 4_096;
