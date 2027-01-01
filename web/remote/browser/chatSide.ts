import type { ChatEvent } from "#app/types/ChatEvent.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";
import type { ChatSelection } from "#app/types/ChatSelection.ts";
import type { ServerResponse } from "node:http";
import { text } from "node:stream/consumers";
import fixture from "#app/agents/chat.fixture.json" with { type: "json" };

/** The conversation side of the fake Mac. A test changes `page` and sends it. */
export class ChatSide {
  page = fixture.page as ChatPage;
  /** What the phone gets when it asks for earlier steps. */
  older: ChatPage = { ...this.page, items: [], before: null };
  /** The row that is shown for the chosen agent, if it is another one. */
  row?: string | null;
  /** Each choice of an agent that the Mac took. */
  readonly choices: string[] = [];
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

  async answer(response: ServerResponse) {
    const body = JSON.parse(await text(response.req));

    if (response.req.url === "/api/chat/earlier") {
      response.end(JSON.stringify(this.eventOf(this.older)));
      return;
    }

    if (body.agent && performance.now() - this.chosenAt < 1_000) {
      response.writeHead(429).end();
      return;
    }

    this.chosen = body;
    response.writeHead(204).end();

    if (body.agent) {
      this.chosenAt = performance.now();
      this.choices.push(body.agent);
    }

    if (!this.isSlow) {
      this.sendUnread();
      this.send();
    }
  }

  send(more: Partial<ChatPage> = {}) {
    this.page = { ...this.page, ...more };

    if (this.chosen?.agent) {
      this.stream?.write(`event: chat\ndata: ${JSON.stringify(this.eventOf(this.page))}\n\n`);
    }
  }

  /** The Mac takes a choice before it has read the log. */
  private sendUnread() {
    const unread = { generation: "unread", items: [], before: null, status: "Waiting" };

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
      page,
    };
  }
}
