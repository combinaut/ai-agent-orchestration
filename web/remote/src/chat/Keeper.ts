import type { Chat, Place } from "#app/live/Chat.ts";
import { ref } from "vue";

const END_PX = 12;

type Held = NonNullable<Place["held"]>;

interface Options {
  chat: Chat;
  root: HTMLElement;
  page: Element;
  /** The step that heads the run of this item. */
  headOf: (id: string) => string | undefined;
}

const sizeOf = ({ scrollHeight, clientHeight, clientWidth }: Element) =>
  `${scrollHeight} ${clientHeight} ${clientWidth}`;

/** Where a part is under the bar, in the pixels of the page, also while the page comes in smaller. */
function placeOf(part: Element, page: Element) {
  const whole = page.getBoundingClientRect();
  const { top, height } = part.getBoundingClientRect();
  const scale = whole.height / page.clientHeight || 1;
  const bar = parseFloat(getComputedStyle(page).scrollPaddingTop) || 0;

  return { top: (top - whole.top) / scale - bar, height: height / scale };
}

const isHead = ({ dataset }: HTMLElement) => "fold" in dataset;
const idOf = ({ dataset }: HTMLElement) => dataset["item"] ?? "";

/** Follows the end, or holds the first visible item while the page around it changes. */
export class Keeper {
  readonly isFollowing = ref(true);
  private readonly options: Options;
  /** The layout of the last known place. In another layout the place is restored. */
  private size = "";
  private isFolding = false;
  /** Where `settle` left the page for a reader. Only another place is a scroll by the reader. */
  private heldAt?: number;

  constructor(options: Options) {
    this.options = options;
    this.isFollowing.value = options.chat.place.isFollowing;
    this.settle();
  }

  scrolled() {
    if (this.isSettled()) {
      this.noteMove();
    } else {
      this.settle();
    }
  }

  beforeUpdate() {
    if (this.isSettled() && !this.isFolding) {
      this.noteMove();
    }
  }

  updated() {
    this.settle();

    if (this.isFolding) {
      this.isFolding = false;
      this.note();
    }
  }

  /** Call before a run of steps opens or closes: its line stays under the finger. */
  holdForFold() {
    this.hold();
    this.isFolding = true;
  }

  goToNow() {
    this.options.chat.goToNow();
    this.isFollowing.value = true;
    this.settle();
  }

  /** The last item within one screen below the view. Who follows the end is near all. */
  near(): string | undefined {
    const { page, chat } = this.options;
    const line = page.getBoundingClientRect().bottom + page.clientHeight;
    const last = this.items().findLast((item) => item.getBoundingClientRect().top < line);

    return chat.place.isFollowing || !last ? undefined : idOf(last);
  }

  settle() {
    const { page, chat } = this.options;
    this.heldAt = undefined;

    if (chat.place.isFollowing) {
      page.scrollTop = page.scrollHeight;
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
    if (this.options.page.scrollTop !== this.heldAt) {
      this.note();
    }
  }

  private note() {
    const { page, chat } = this.options;
    const left = page.scrollHeight - page.clientHeight - page.scrollTop;
    const isAtEnd = left < END_PX && !chat.talk.value?.behind;

    if (isAtEnd || this.items().length === 0) {
      this.save({ isFollowing: true });
    } else {
      this.hold();
    }
  }

  private hold() {
    const { page } = this.options;
    const part = this.items().find((item) => {
      const { top, height } = placeOf(item, page);

      return top + height > 0;
    });

    if (!part) {
      this.save({ isFollowing: false });
      return;
    }

    const { top, height } = placeOf(part, page);
    const share = -top / Math.max(1, height);
    const held = { id: idOf(part), isFold: isHead(part), top, share };
    this.save({ isFollowing: false, held: { ...held, width: page.clientWidth } });
  }

  private save(place: Place) {
    this.options.chat.place = place;
    this.isFollowing.value = place.isFollowing;
  }

  /** How far the held item is from its place. Turned text keeps the share that was read. */
  private wayTo(held: Held) {
    const { page } = this.options;
    const part = this.partOf(held);

    if (!part) {
      return 0;
    }

    const { top, height } = placeOf(part, page);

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
    return [...this.options.root.querySelectorAll<HTMLElement>("[data-item]")];
  }
}
