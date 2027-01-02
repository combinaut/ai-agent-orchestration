import type { Chat, Place } from "#app/live/Chat.ts";
import { ref } from "vue";

const END_PX = 12;

type Held = NonNullable<Place["held"]>;

interface Options {
  chat: Chat;
  root: HTMLElement;
  page: Element;
  /** A finger on the page moves it. Nothing else does so then. */
  isTouched: () => boolean;
  /** The step that heads the run of this item. */
  headOf: (id: string) => string | undefined;
}

const sizeOf = ({ scrollHeight, clientHeight, clientWidth }: Element) =>
  `${scrollHeight} ${clientHeight} ${clientWidth}`;

const endOf = ({ scrollHeight, clientHeight }: Element) => scrollHeight - clientHeight;

/** Finds the place of a part under the bar, in the pixels of the page, also while the page comes in smaller. */
function rulerOf(page: Element) {
  const whole = page.getBoundingClientRect();
  const scale = whole.height / page.clientHeight || 1;
  const bar = parseFloat(getComputedStyle(page).scrollPaddingTop) || 0;

  return (part: Element) => {
    const { top, height } = part.getBoundingClientRect();

    return { top: (top - whole.top) / scale - bar, height: height / scale };
  };
}

/** How many parts come before the line. They stand in the order of the page, so few are measured. */
function countBefore(parts: readonly HTMLElement[], isBefore: (part: HTMLElement) => boolean) {
  let [from, to] = [0, parts.length];

  while (from < to) {
    const middle = Math.floor((from + to) / 2);
    const part = parts[middle];

    if (part && isBefore(part)) {
      from = middle + 1;
    } else {
      to = middle;
    }
  }

  return from;
}

const isHead = ({ dataset }: HTMLElement) => "fold" in dataset;
const idOf = ({ dataset }: HTMLElement) => dataset["item"] ?? "";

/** Follows the end, or holds the first visible item while the page around it changes. */
export class Keeper {
  readonly isFollowing = ref(true);
  private readonly options: Options;
  /** The layout of the last known place. In another layout the place is restored. */
  private size = "";
  /** The end of the page in that layout. */
  private end = 0;
  private isFolding = false;
  private parts?: readonly HTMLElement[];
  /** Where `settle` left the page for a reader. Only another place is a scroll by the reader. */
  private heldAt?: number;
  /** The place that this page was last put at, or that it noted. */
  private known?: Place;

  constructor(options: Options) {
    this.options = options;
    this.isFollowing.value = options.chat.place.isFollowing;
    this.settle();
  }

  scrolled() {
    if (this.isSettled() || this.options.isTouched()) {
      this.noteMove();
    } else {
      this.settle();
    }
  }

  beforeUpdate() {
    if ((this.isSettled() || this.options.isTouched()) && !this.isFolding) {
      this.noteMove();
    }
  }

  updated() {
    this.parts = undefined;
    this.settle();

    if (this.isFolding) {
      this.isFolding = false;
      this.note();
    }
  }

  /** The layout may be another one. */
  resized() {
    if (!this.isSettled()) {
      this.settle();
    }
  }

  /** Call before a run of steps opens or closes: its line stays under the finger. */
  holdForFold() {
    this.hold();
    this.isFolding = true;
  }

  goToNow() {
    this.options.chat.goToNow();
    this.settle();
  }

  /** The last item within one screen below the view. Who follows the end is near all. */
  near(): string | undefined {
    const { page, chat } = this.options;
    const line = page.getBoundingClientRect().bottom + page.clientHeight;
    const items = this.items();
    const last = items[countBefore(items, (item) => item.getBoundingClientRect().top < line) - 1];

    return chat.place.isFollowing || !last ? undefined : idOf(last);
  }

  settle() {
    const { page, chat, isTouched } = this.options;

    if (isTouched()) {
      return;
    }

    this.heldAt = undefined;
    this.known = chat.place;
    this.isFollowing.value = chat.place.isFollowing;
    this.end = endOf(page);

    if (chat.place.isFollowing) {
      if (this.end - page.scrollTop > 1) {
        page.scrollTop = page.scrollHeight;
      }
    } else if (chat.place.held) {
      const way = this.wayTo(chat.place.held);

      // WebKit ends a scroll by key at each write, also of the same place.
      if (Math.abs(way) >= 1) {
        // WebKit cuts off the part after the point.
        page.scrollTop = Math.round(page.scrollTop + way);
      }

      this.heldAt = page.scrollTop;
    }

    this.size = sizeOf(page);
  }

  private isSettled() {
    return sizeOf(this.options.page) === this.size;
  }

  private noteMove() {
    const { page, chat } = this.options;

    // A place that the conversation has changed waits for `settle`.
    if (page.scrollTop !== this.heldAt && chat.place === this.known) {
      this.note();
    }
  }

  private note() {
    const { page, chat } = this.options;
    // Words that came under a finger do not count as a scroll by the reader.
    const end = chat.place.isFollowing ? Math.min(endOf(page), this.end) : endOf(page);
    const isAtEnd = end - page.scrollTop < END_PX && !chat.talk.value?.behind;

    if (isAtEnd || this.items().length === 0) {
      this.save({ isFollowing: true });
    } else {
      this.hold();
    }
  }

  private hold() {
    const { page } = this.options;
    const placeOf = rulerOf(page);
    const items = this.items();
    const isAbove = (item: HTMLElement) => {
      const { top, height } = placeOf(item);

      return top + height <= 0;
    };
    const part = items[countBefore(items, isAbove)];

    if (!part) {
      this.save({ isFollowing: false });
      return;
    }

    const { top, height } = placeOf(part);
    const share = -top / Math.max(1, height);
    const held = { id: idOf(part), isFold: isHead(part), top, share };
    this.save({ isFollowing: false, held: { ...held, width: page.clientWidth } });
  }

  private save(place: Place) {
    this.options.chat.place = place;
    this.known = place;
    this.isFollowing.value = place.isFollowing;
  }

  /** How far the held item is from its place. Turned text keeps the share that was read. */
  private wayTo(held: Held) {
    const { page } = this.options;
    const part = this.partOf(held);

    if (!part) {
      return 0;
    }

    const { top, height } = rulerOf(page)(part);

    const isTurned = held.width !== page.clientWidth && held.share > 0;

    return top - (isTurned ? -held.share * height : held.top);
  }

  private partOf({ id, isFold }: Held) {
    const parts = this.items();
    const head = this.options.headOf(id);

    return (
      parts.find((part) => idOf(part) === id && isHead(part) === isFold) ??
      parts.find((part) => isHead(part) && idOf(part) === head)
    );
  }

  private items() {
    this.parts ??= [...this.options.root.querySelectorAll<HTMLElement>("[data-item]")];

    return this.parts;
  }
}
