import {
  isApart,
  isNext,
  type Talk,
  type Window,
  withEarlier,
  withLatest,
} from "#app/chat/talk.ts";

/** Pages asked for until the newest words reach the kept ones. */
const MOST_PAGES = 3;

interface Hooks {
  kept: () => Talk | undefined;
  load: (before: string) => Promise<Window | undefined>;
  /** Takes words that go on behind the kept ones, or in their place. */
  put: (page: Window) => void;
}

/** Fills the gap when the newest window of a busy agent does not reach the kept words. */
export class Gap {
  private readonly hooks: Hooks;
  /** The newest words, while they wait. */
  private open?: { talk: Talk };

  constructor(hooks: Hooks) {
    this.hooks = hooks;
  }

  take(page: Window) {
    if (page.items.length === 0) {
      this.forget();
      this.hooks.put(page);
    } else if (this.open) {
      this.open.talk = withLatest(this.open.talk, page, false);
      this.join();
    } else {
      this.open = { talk: withLatest(undefined, page, false) };
      this.join();
      void this.fill(this.open);
    }
  }

  forget() {
    this.open = undefined;
  }

  private join() {
    const kept = this.hooks.kept();

    if (this.open && !(kept && this.open.talk.before && isApart(kept, this.open.talk))) {
      this.end();
    }
  }

  /** Shows the newest words as they are. */
  end() {
    const talk = this.open?.talk;
    this.open = undefined;

    if (talk) {
      this.hooks.put(talk);
    }
  }

  private async fill(gap: Gap["open"], pages = MOST_PAGES) {
    if (!gap || this.open !== gap) {
      return;
    }

    if (pages === 0) {
      this.end();
    } else {
      await this.loadOne(gap);
      await this.fill(gap, pages - 1);
    }
  }

  private async loadOne(gap: NonNullable<Gap["open"]>) {
    const { before } = gap.talk;
    const page = before ? await this.hooks.load(before) : undefined;

    if (this.open !== gap || gap.talk.before !== before) {
      return;
    }

    if (page && isNext(gap.talk, page)) {
      gap.talk = withEarlier(gap.talk, page);
      this.join();
    } else {
      this.end();
    }
  }
}
