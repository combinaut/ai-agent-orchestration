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
  private leases = 0;
  private stream?: ServerResponse;
  private chosen?: ChatSelection;

  open(stream: ServerResponse) {
    this.stream = stream;
    this.leases += 1;
    this.chosen = undefined;
    stream.write(`event: chat-lease\ndata: lease-${this.leases}\n\n`);
  }

  async answer(response: ServerResponse) {
    const body = JSON.parse(await text(response.req));

    if (response.req.url === "/api/chat/earlier") {
      response.end(JSON.stringify(this.eventOf(this.older)));
      return;
    }

    this.chosen = body;
    response.writeHead(204).end();
    this.send();
  }

  send(more: Partial<ChatPage> = {}) {
    this.page = { ...this.page, ...more };

    if (this.chosen?.agent) {
      this.stream?.write(`event: chat\ndata: ${JSON.stringify(this.eventOf(this.page))}\n\n`);
    }
  }

  private eventOf(page: ChatPage): ChatEvent {
    const { lease = "", epoch = 0, agent } = this.chosen ?? {};

    return { lease, epoch, agent: agent ?? "", page };
  }
}
