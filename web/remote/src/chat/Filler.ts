import type { Chat, Reader } from "#app/live/Chat.ts";

/** Screens of words above the view: it fills up to `most` and begins again below `least`. */
const SCREENS = { least: 3, most: 5 };
const STILL_MS = 120;

interface Options {
  chat: Chat;
  page: Element;
  near: Reader["near"];
  /** The page is taken down. */
  signal: AbortSignal;
}

/** Keeps enough of the conversation above the view. */
export class Filler implements Reader {
  readonly near: Reader["near"];
  private readonly options: Options;
  private isFilling = true;
  /** Called when the last finger leaves the page. */
  onLift?: () => void;
  isTouched = false;
  private movedAt = -Infinity;

  constructor(options: Options) {
    this.options = options;
    this.near = options.near;
    this.listen();
  }

  check() {
    const { chat, page } = this.options;
    const screens = this.isFilling ? SCREENS.most : SCREENS.least;
    this.isFilling = page.scrollTop < screens * page.clientHeight;

    if (this.isFilling) {
      void chat.loadEarlier(this);
    }
  }

  /** iOS breaks off the swing of a page that is moved by script. */
  async still(): Promise<void> {
    const left = this.isTouched ? STILL_MS : this.movedAt + STILL_MS - performance.now();

    if (left > 0 && !this.isAtEnd() && !this.options.signal.aborted) {
      await new Promise((done) => setTimeout(done, left));
      await this.still();
    }
  }

  private listen() {
    const { page, signal } = this.options;
    const options = { passive: true, signal };
    const touched = ({ type, target, touches }: Event & Partial<TouchEvent>) => {
      this.isTouched = touches !== undefined && touches.length > 0;

      if (type === "touchstart") {
        // A touched part that leaves the page tells only itself of the end.
        target?.addEventListener("touchend", touched, options);
        target?.addEventListener("touchcancel", touched, options);
      } else if (!this.isTouched) {
        this.onLift?.();
      }
    };

    for (const touch of ["touchstart", "touchend", "touchcancel"]) {
      page.addEventListener(touch, touched, options);
    }

    page.addEventListener("scroll", () => this.scrolled(), options);
  }

  private scrolled() {
    this.movedAt = performance.now();
    this.check();
  }

  private isAtEnd() {
    return this.options.chat.place.isFollowing && !this.isTouched;
  }
}
