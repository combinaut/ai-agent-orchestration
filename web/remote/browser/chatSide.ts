import type { ChatEvent } from "#app/types/ChatEvent.ts";
import { SaySide } from "#browser/saySide.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";
import type { ChatSelection } from "#app/types/ChatSelection.ts";
import type { ServerResponse } from "node:http";
import { text } from "node:stream/consumers";
import fixture from "#app/agents/chat.fixture.json" with { type: "json" };

/** The conversation side of the fake Mac. A test changes `page` and sends it. */
export class ChatSide {
  upload: (response: ServerResponse) => void = (response) => {
    response.writeHead(204).end();
  };
  readonly inbox = new SaySide();
  page = fixture.page as ChatPage;
  /** The whole conversation, if it is longer than `page`. */
  log: ChatItem[] = [];
  /** How many items one earlier page has. */
  pageSize = 40;
  /** Each question for earlier steps, also one that came too soon. */
  asked = 0;
  /** How many questions the Mac still takes at `countedAt`. */
  private room = 4;
  private countedAt = 0;
  /** Questions that came while another one was open. */
  overlaps = 0;
  isBroken = false;
  private isAnswering = false;
  /** The row that is shown for the chosen agent, if it is another one. */
  row?: string | null;
  /** Whether the shown agent can get messages. An older Mac does not say it. */
  canSend?: boolean;
  /** Each choice of an agent that the Mac took. */
  readonly choices: string[] = [];
  /** The seat that came with the last choice. */
  seat?: string;
  /** A slow Mac takes a choice and sends no page. */
  isSlow = false;
  private chosenAt = -Infinity;
  private leases = 0;
  private stream?: ServerResponse;
  private chosen?: ChatSelection;

  open(stream: ServerResponse) {
    this.stream = stream;
    this.leases += 1;
    this.chosen = undefined;
    this.chosenAt = -Infinity;
    stream.write(`event: chat-lease\ndata: lease-${this.leases}\n\n`);
  }

  /** The lease and epoch of the last choice of an agent. */
  get address() {
    return this.chosen?.agent ? this.chosen : undefined;
  }

  private tooSoon(agent?: string) {
    return agent && performance.now() - this.chosenAt < 1000;
  }

  async answer(response: ServerResponse) {
    if (response.req.url === "/api/chat/upload") {
      return this.upload(response);
    }

    if (/\/sen[dt]$/.test(response.req.url ?? "")) {
      await this.inbox.answer(response, this.address);
      return;
    }

    const body = JSON.parse(await text(response.req));

    if (response.req.url === "/api/chat/earlier") {
      await this.answerEarlier(response, body.before);
      return;
    }

    if (this.tooSoon(body.agent)) {
      response.writeHead(429).end();
      return;
    }

    this.chosen = body;
    response.writeHead(204).end();

    if (body.agent) {
      this.chosenAt = performance.now();
      this.choices.push(body.agent);
      this.seat = body.seat;
    }

    if (!this.isSlow) {
      this.sendUnread();
      this.send();
    }
  }

  /** Shows the last items of a long conversation. */
  startLog(log: ChatItem[], shown: number) {
    this.log = log;
    const from = log.length - shown;
    this.page = { ...this.page, generation: "log", items: log.slice(from), before: `${from}` };
  }

  /** Four questions at once, then one per second. */
  private isBusy() {
    const now = performance.now();
    this.room = Math.min(4, this.room + (now - this.countedAt) / 1_000);
    this.countedAt = now;

    if (this.room < 1) {
      return true;
    }

    this.room -= 1;

    return false;
  }

  private async answerEarlier(response: ServerResponse, before: string) {
    this.asked += 1;

    if (this.isBusy()) {
      response.writeHead(429).end();
      return;
    }

    this.overlaps += this.isAnswering ? 1 : 0;
    this.isAnswering = true;
    await new Promise((done) => setTimeout(done, 30));
    this.isAnswering = false;

    if (this.isBroken) {
      response.writeHead(503).end();
      return;
    }

    const end = this.log.length > 0 ? Number(before) : 0;
    const from = Math.max(0, end - this.pageSize);
    const items = this.log.slice(from, end);
    const page = { ...this.page, items, before: from === 0 ? null : `${from}` };
    response.end(JSON.stringify(this.eventOf(page)));
  }

  send(more: Partial<ChatPage> = {}) {
    this.page = { ...this.page, ...more };

    if (this.chosen?.agent) {
      this.tell("chat", JSON.stringify(this.eventOf(this.page)));
    }
  }

  /** The Mac takes a choice before it has read the log. */
  private sendUnread() {
    const unread = { generation: "", items: [], before: null, status: "Waiting" };

    if (this.chosen?.agent) {
      this.tell("chat", JSON.stringify(this.eventOf(unread)));
    }
  }

  /** Sends any event on the open stream. */
  tell(event: string, data: string) {
    this.stream?.write(`event: ${event}\ndata: ${data}\n\n`);
  }

  /** The Mac ends the stream; the browser opens the next one. */
  drop() {
    this.stream?.end();
  }

  private eventOf(page: ChatPage): ChatEvent {
    const { lease = "", epoch = 0, agent } = this.chosen ?? {};

    return {
      lease,
      epoch,
      agent: agent ?? "",
      row: this.row === undefined ? (agent ?? null) : this.row,
      ...(this.canSend !== undefined && { can_send: this.canSend }),
      page,
    };
  }
}
