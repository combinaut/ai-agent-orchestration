import {
  hasRoom,
  isNext,
  type Talk,
  type Window,
  withEarlier,
  withLatest,
} from "#app/chat/talk.ts";
import { Gap } from "#app/live/Gap.ts";
import { Kept } from "#app/live/Kept.ts";
import { Late } from "#app/live/Late.ts";
import { UNREADABLE } from "#app/live/pause.ts";
import { readChat } from "#app/live/readChat.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { ChatEarlier } from "#app/types/ChatEarlier.ts";
import type { ChatEvent } from "#app/types/ChatEvent.ts";
import type { ChatPage } from "#app/types/ChatPage.ts";
import type { ChatSelection } from "#app/types/ChatSelection.ts";
import { computed, ref, shallowRef } from "vue";

const RETRY_AFTER_MS = [1_500, 3_000, 6_000];
/** The Mac takes one choice per second, and one earlier page after a burst. */
const PACE_MS = 1_050;
const PAGE_LIMIT_MS = 8_000;
const EARLIER_RETRIES = 2;
/** The generation of a page while the Mac has not read the log. */
const UNREAD = "";
const BUSY = "The Mac is busy.";
const UNAVAILABLE = "The Mac cannot show this conversation.";

interface Hooks {
  post: (path: string, body: unknown) => Promise<Response>;
  lock: () => void;
  /** The Mac has confirmed the session since the page came into view. */
  isConfirmed: () => boolean;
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

/** What the page knows of its reader. */
export interface Reader {
  /** The last item that the reader is near. None stands for the end. */
  near: () => string | undefined;
  /** Ends when no finger and no swing moves the page. */
  still: () => Promise<void>;
}

/** Holds the one conversation that the phone watches, and the words of closed ones. It lives in memory only. */
export class Chat {
  readonly talk = shallowRef<Talk>();
  readonly status = ref("");
  /** The row of the agent that is shown now. Null when the agent is gone. */
  readonly row = ref<string | null>();
  /** The newest page belongs to the open stream and to this agent. */
  readonly isLive = ref(false);
  readonly trouble = ref<Trouble>();
  readonly earlier = ref<"idle" | "loading" | "failed" | "full">("idle");
  /** The words of the newest page hold for a moment while the stream changes. */
  readonly isNow = computed(
    () => this.isLive.value || (this.wasLive.value && !this.late.isOn.value),
  );
  /** The kept words wait for a new page long enough to be worth a word. */
  readonly isOld = computed(
    () =>
      this.talk.value !== undefined &&
      !this.isProven.value &&
      (this.late.isOn.value || this.trouble.value !== undefined),
  );
  /** The first words are still to come. A lost stream or a long wait ends it until the next try. */
  readonly isLoading = computed(
    () => !this.talk.value?.items.length && this.row.value !== null && !this.firstLate.isOn.value,
  );
  /** No words have come for so long that the page says so. */
  readonly isQuiet = computed(
    () => !this.talk.value?.items.length && this.row.value !== null && this.quiet.isOn.value,
  );
  place: Place = { isFollowing: true };
  /** Each step of an open run. */
  readonly openSteps = ref(new Set<string>());
  private readonly hooks: Hooks;
  private readonly wasLive = ref(false);
  /** The open stream has sent the kept words. */
  readonly isProven = ref(false);
  private readonly late = new Late();
  private readonly firstLate = new Late(PAGE_LIMIT_MS);
  private readonly quiet = new Late(PAGE_LIMIT_MS);
  private newest?: ChatPage;
  private readonly gap = new Gap({
    kept: () => this.talk.value,
    load: (before) => this.loadGap(before),
    put: (page) => this.put(page),
  });
  private readonly kept = new Kept();
  /** The reader was away, and the Mac has sent no words since. */
  private isBack = false;
  /** The Mac reads one earlier page at a time. */
  private reading: Promise<unknown> = Promise.resolve();
  /** Ends the wait before an earlier page is asked for again. */
  private endPause = () => {};
  /** The last known row of the kept conversation. */
  private agent?: string;
  /** The role of that agent, which its successor takes over. */
  private seat?: string;
  /** The agent of the last choice. */
  private chosen: string | null = null;
  private isWatching = false;
  /** The reader went back. The words stay while the page slides out. */
  private isClosed = false;
  private leaseId?: string;
  private epoch = 0;
  private askedAt = -Infinity;
  /** A choice is on its way, and its first page is not here yet. */
  private isAsking = false;
  private retries = 0;
  private timer?: ReturnType<typeof setTimeout>;

  constructor(hooks: Hooks) {
    this.hooks = hooks;
  }

  watch(agent: string, seat?: string) {
    if (agent !== this.agent || this.isClosed) {
      this.putAway();
      this.takeBack(agent, seat);
      this.agent = agent;
    } else if (this.isWatching && !this.trouble.value) {
      return;
    }

    this.seat = seat;
    this.isWatching = true;
    this.quiet.wait();
    this.again();
  }

  close() {
    if (!this.isClosed) {
      this.rest();
      this.isClosed = true;
    }
  }

  /** Stops watching. The words of a closed conversation leave the page. */
  rest() {
    if (this.isWatching) {
      this.isWatching = false;
      this.isBack = true;
      this.stop();
      this.endNow();
      void this.ask();
    }

    if (this.isClosed) {
      this.putAway();
    }
  }

  /** The open stream can carry a conversation. */
  lease(id: string) {
    this.stop();
    this.leaseId = id;
    this.epoch = 0;
    this.askedAt = -Infinity;

    if (this.isWatching && this.agent && !this.talk.value) {
      this.takeBack(this.agent, this.seat);
    }

    if (this.isWatching) {
      this.quiet.wait();
      this.again();
    }
  }

  /** The stream is gone, and its lease with it. */
  unlease() {
    this.leaseId = undefined;
    this.stop();
    this.firstLate.skip();
  }

  /** The page is out of view. */
  leave() {
    this.unlease();
    this.isBack = true;
    this.quiet.end();
    this.endNow();
  }

  /** Nothing stays in view. The words wait for the same device. */
  hide() {
    this.leave();
    this.isWatching = false;
    this.putAway();
  }

  see(agents: AgentsSnapshot) {
    this.kept.see(agents);
  }

  forgetKept() {
    this.kept.clear();
  }

  again() {
    this.retries = 0;
    this.trouble.value = undefined;
    void this.ask();
  }

  tryAgain() {
    this.firstLate.end();
    this.quiet.end();
    this.quiet.wait();
    this.again();
  }

  /** The list of agents tells of this one again. */
  recover() {
    if (this.isWatching && this.trouble.value?.isOver) {
      this.again();
    }
  }

  receive(text: string) {
    const event = readChat(text);

    if (!event) {
      this.damaged();
    } else if (this.isOurs(event)) {
      this.show(event);
    }
  }

  private show(event: ChatEvent) {
    clearTimeout(this.timer);
    this.isAsking = false;
    this.retries = 0;
    this.trouble.value = undefined;
    this.newest = event.page.items.length === 0 ? this.newest : event.page;
    this.row.value = event.row;
    this.agent = event.row ?? this.agent;
    this.gap.take(event.page);
    this.status.value = event.page.status;
    this.isLive.value = true;
    this.wasLive.value = true;
    this.proveWords(event.page);
  }

  private put(page: Window) {
    if (this.isOver(page)) {
      this.talk.value = undefined;
      this.place = { isFollowing: true };
    }

    if (page.items.length > 0) {
      this.isBack = false;
    }

    this.talk.value = withLatest(this.talk.value, page, !this.place.isFollowing);
  }

  /** The words belong to another conversation, and the reader was away or follows the end. */
  private isOver({ generation }: Window) {
    return (
      generation !== UNREAD &&
      generation !== this.talk.value?.generation &&
      (this.isBack || this.place.isFollowing)
    );
  }

  /** An empty page proves no kept words. */
  private proveWords(page: ChatPage) {
    const hasWords = this.talk.value?.items.length !== 0;

    if (page.items.length > 0 || !hasWords) {
      this.isProven.value = true;
      this.late.end();
    }

    if (hasWords) {
      this.firstLate.end();
    } else {
      this.firstLate.wait();
    }
  }

  /** Further damage while a retry waits changes nothing. */
  private damaged() {
    if (this.isWatching && (this.isLive.value || this.isAsking)) {
      this.fail(UNREADABLE);
    }
  }

  goToNow() {
    this.place = { isFollowing: true };
    this.gap.end();

    if (this.newest && this.talk.value?.behind) {
      this.talk.value = withLatest(this.talk.value, this.newest, false);
    }
  }

  retryEarlier() {
    this.earlier.value = "idle";
  }

  /** Loads one page before the kept words, if the Mac has one and there is room. */
  async loadEarlier(reader: Reader) {
    const body = this.nextEarlier();

    if (!body) {
      return;
    }

    if (this.talk.value && !hasRoom(this.talk.value, reader.near())) {
      this.earlier.value = "full";
      return;
    }

    this.earlier.value = "loading";
    const event = await this.readEarlier(body);

    if (this.isAsked(body.lease, body.epoch)) {
      await reader.still();
    }

    if (this.isAsked(body.lease, body.epoch)) {
      this.addEarlier({ before: body.before, near: reader.near(), event });
    }
  }

  private async loadGap(before: string) {
    const { leaseId: lease, epoch } = this;
    const event = lease ? await this.readEarlier({ lease, epoch, before }) : undefined;

    return event && this.isOurs(event) ? event.page : undefined;
  }

  private nextEarlier(): ChatEarlier | undefined {
    const { leaseId: lease, epoch } = this;
    const before = this.talk.value?.before;

    return before && lease && this.canLoad() ? { lease, epoch, before } : undefined;
  }

  private canLoad() {
    return (
      this.isProven.value &&
      this.row.value !== null &&
      (this.earlier.value === "idle" || this.earlier.value === "full")
    );
  }

  private async readEarlier(body: ChatEarlier): Promise<ChatEvent | undefined> {
    const asked = this.reading.then(() =>
      this.isAsked(body.lease, body.epoch) ? this.askEarlier(body) : undefined,
    );
    this.reading = asked;
    const response = await asked;

    return response?.ok ? readChat(await response.text()) : undefined;
  }

  private async askEarlier(
    body: ChatEarlier,
    retries = EARLIER_RETRIES,
  ): Promise<Response | undefined> {
    const response = await this.post("/api/chat/earlier", body);

    if (response?.status !== 429 || retries === 0 || !this.isAsked(body.lease, body.epoch)) {
      return response;
    }

    await new Promise<void>((done) => {
      const timer = setTimeout(done, PACE_MS);
      this.endPause = () => {
        clearTimeout(timer);
        done();
      };
    });

    return this.isAsked(body.lease, body.epoch) ? this.askEarlier(body, retries - 1) : undefined;
  }

  private addEarlier(asked: { before: string; near?: string; event?: ChatEvent }) {
    const { before, near, event } = asked;
    const talk = this.talk.value;

    if (talk?.before !== before) {
      this.earlier.value = "idle";
    } else if (event && this.isOurs(event) && isNext(talk, event.page)) {
      this.talk.value = withEarlier(talk, event.page, near);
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
    return this.isWatching && this.isAsked(lease, epoch) && agent === this.chosen;
  }

  /** Tells the Mac which agent the phone watches now, or that it watches none. */
  private async ask() {
    this.stop();

    if (!this.leaseId) {
      return;
    }

    if (!this.isWatching || !this.agent) {
      await this.choose(this.leaseId, { agent: null });
      return;
    }

    const early = this.askedAt + PACE_MS - performance.now();

    if (early > 0) {
      this.timer = setTimeout(() => void this.ask(), early);
    } else {
      this.awaitPage();
      await this.choose(this.leaseId, { agent: this.agent, ...(this.seat && { seat: this.seat }) });
    }
  }

  private async choose(lease: string, choice: Pick<ChatSelection, "agent" | "seat">) {
    this.epoch += 1;
    this.chosen = choice.agent;
    const { epoch } = this;
    const response = await this.post("/api/chat", { lease, epoch, ...choice });

    // A page that is here proves the choice.
    if (this.isAsking && response?.status !== 204 && this.isAsked(lease, epoch)) {
      this.fail(response?.status === 429 ? BUSY : UNAVAILABLE);
    }
  }

  private awaitPage() {
    this.askedAt = performance.now();
    this.isAsking = true;
    this.timer = setTimeout(() => this.fail(UNAVAILABLE), PAGE_LIMIT_MS);
  }

  /** Names the trouble and asks again, until the last retry. */
  private fail(text: string) {
    this.stop();
    const after = RETRY_AFTER_MS[this.retries];
    this.trouble.value = { text, isOver: after === undefined };
    this.wasLive.value = false;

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
    this.endPause();
    this.gap.forget();
    this.isAsking = false;
    this.isLive.value = false;
    this.isProven.value = false;
    this.earlier.value = "idle";

    if (this.isWatching) {
      this.late.wait();
    }
  }

  private endNow() {
    this.wasLive.value = false;
    this.late.end();
  }

  private putAway() {
    const { agent, seat, place } = this;
    const talk = this.talk.value;

    if (agent && talk?.items.length) {
      const newest = talk.behind && this.newest;
      const openSteps = this.openSteps.value;
      this.kept.keep({ agent, seat, talk, place, newest, openSteps });
    }

    this.forget();
  }

  private takeBack(agent: string, seat?: string) {
    const chat = this.hooks.isConfirmed() ? this.kept.take({ agent, seat }) : undefined;

    if (chat) {
      this.isBack = true;
      this.newest = chat.newest;
      this.place = chat.place;
      this.openSteps.value = chat.openSteps;
      this.talk.value = chat.talk;
    }
  }

  private forget() {
    this.endNow();
    this.firstLate.end();
    this.quiet.end();
    this.isClosed = false;
    this.isBack = false;
    this.agent = undefined;
    this.chosen = null;
    this.newest = undefined;
    this.talk.value = undefined;
    this.status.value = "";
    this.row.value = undefined;
    this.trouble.value = undefined;
    this.openSteps.value = new Set();
    this.place = { isFollowing: true };
  }
}
