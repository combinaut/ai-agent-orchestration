import { type Talk, withEarlier, withLatest } from "#app/chat/talk.ts";
import { readChat } from "#app/live/readChat.ts";
import type { ChatEvent } from "#app/types/ChatEvent.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";
import { ref, shallowRef } from "vue";

const RETRY_AFTER_MS = [1_500, 3_000, 6_000];
const BUSY = "The Mac is busy.";
const UNAVAILABLE = "The Mac cannot show this conversation.";

interface Hooks {
  post: (path: string, body: unknown) => Promise<Response>;
  lock: () => void;
}

/** `isOver` says that the page has stopped trying. */
export interface Trouble {
  text: string;
  isOver: boolean;
}

/** Where a reader is in the conversation. It follows the end, or holds one item. */
export interface Place {
  isFollowing: boolean;
  held?: { id: string; isFold: boolean; top: number; share: number; width: number };
}

/** Holds the one conversation that the phone watches. It lives in memory only. */
export class Chat {
  readonly talk = shallowRef<Talk>();
  readonly status = ref("");
  /** The newest page belongs to the open stream and to this agent. */
  readonly isLive = ref(false);
  readonly trouble = ref<Trouble>();
  readonly earlier = ref<"idle" | "loading" | "failed">("idle");
  readonly updatedUtc = ref<number>();
  place: Place = { isFollowing: true };
  private readonly hooks: Hooks;
  private newest?: ChatPage;
  /** The agent of the kept conversation. */
  private agent?: string;
  private isWatching = false;
  private leaseId?: string;
  private epoch = 0;
  private retries = 0;
  private timer?: ReturnType<typeof setTimeout>;

  constructor(hooks: Hooks) {
    this.hooks = hooks;
  }

  watch(agent: string) {
    if (agent !== this.agent) {
      this.forget();
      this.agent = agent;
    }

    this.isWatching = true;
    this.again();
  }

  /** Stops watching and keeps the words. */
  rest() {
    if (this.isWatching) {
      this.isWatching = false;
      this.stop();
      void this.ask();
    }
  }

  /** The open stream can carry a conversation. */
  lease(id: string) {
    this.stop();
    this.leaseId = id;
    this.epoch = 0;

    if (this.isWatching) {
      this.again();
    }
  }

  /** The stream is gone, and its lease with it. */
  unlease() {
    this.leaseId = undefined;
    this.stop();
  }

  clear() {
    this.unlease();
    this.isWatching = false;
    this.forget();
  }

  again() {
    this.retries = 0;
    this.trouble.value = undefined;
    void this.ask();
  }

  receive(text: string) {
    const event = readChat(text);

    if (!event || !this.isOurs(event)) {
      return;
    }

    clearTimeout(this.timer);
    this.retries = 0;
    this.trouble.value = undefined;
    this.newest = event.page;
    this.talk.value = withLatest(this.talk.value, event.page, !this.place.isFollowing);
    this.status.value = event.page.status;
    this.updatedUtc.value = Math.floor(Date.now() / 1_000);
    this.isLive.value = true;
  }

  goToNow() {
    this.place = { isFollowing: true };

    if (this.newest && this.talk.value?.behind) {
      this.talk.value = withLatest(this.talk.value, this.newest, false);
    }
  }

  async loadEarlier() {
    const talk = this.talk.value;
    const { leaseId: lease, epoch } = this;

    if (!talk?.before || !lease || this.earlier.value === "loading") {
      return;
    }

    this.earlier.value = "loading";
    const response = await this.post("/api/chat/earlier", { lease, epoch, before: talk.before });
    const event = response?.ok ? readChat(await response.text()) : undefined;

    if (this.isAsked(lease, epoch)) {
      this.addEarlier(talk.before, event);
    }
  }

  private addEarlier(before: string, event?: ChatEvent) {
    const talk = this.talk.value;
    const isNext = talk?.before === before && talk.generation === event?.page.generation;

    if (event && talk && isNext && this.isOurs(event)) {
      this.talk.value = withEarlier(talk, event.page);
      this.earlier.value = "idle";
    } else {
      this.earlier.value = "failed";
    }
  }

  /** No newer choice and no newer stream came since. */
  private isAsked(lease: string, epoch: number) {
    return lease === this.leaseId && epoch === this.epoch;
  }

  private isOurs({ lease, epoch, agent }: ChatEvent) {
    return this.isWatching && this.isAsked(lease, epoch) && agent === this.agent;
  }

  private async ask() {
    this.stop();

    if (!this.leaseId) {
      return;
    }

    this.epoch += 1;
    const { leaseId: lease, epoch } = this;
    const agent = (this.isWatching && this.agent) || null;
    const response = await this.post("/api/chat", { lease, epoch, agent });

    if (agent && this.isAsked(lease, epoch)) {
      this.answered(response?.status);
    }
  }

  private answered(status?: number) {
    if (status === 204) {
      return;
    }

    const after = RETRY_AFTER_MS[this.retries];
    const text = status === 429 ? BUSY : UNAVAILABLE;
    this.trouble.value = { text, isOver: after === undefined };

    if (after !== undefined) {
      this.retries += 1;
      this.timer = setTimeout(() => void this.ask(), after);
    }
  }

  private async post(path: string, body: unknown) {
    const response = await this.hooks.post(path, body).catch(() => undefined);

    if (response?.status === 401) {
      this.hooks.lock();
    }

    return response;
  }

  private stop() {
    clearTimeout(this.timer);
    this.isLive.value = false;
    this.earlier.value = "idle";
  }

  private forget() {
    this.agent = undefined;
    this.newest = undefined;
    this.talk.value = undefined;
    this.status.value = "";
    this.trouble.value = undefined;
    this.updatedUtc.value = undefined;
    this.place = { isFollowing: true };
  }
}
