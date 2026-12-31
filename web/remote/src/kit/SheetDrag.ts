import { dim, fade, opacityOf, placeOf, put, spring } from "#app/kit/spring.ts";
import { Track } from "#app/kit/Track.ts";
import { nextTick } from "vue";

const JUDGE_PX = 6;
const CLOSE_SHARE = 0.42;
const SPEED_REACH_MS = 180;

interface Grip {
  startY: number;
  lastY: number;
  body: Element | null;
  /** Where the sheet stood when the finger took it. */
  held?: number;
  track: Track;
}

interface Sheet {
  opened: () => boolean;
  parts: () => { card: HTMLElement; veil: HTMLElement } | undefined;
  close: (speed: number) => void;
}

const heightOf = (card: HTMLElement) => card.offsetHeight || innerHeight;
const isLong = (body: Element) => body.scrollHeight > body.clientHeight + 1;
/** Above its place the sheet gives way less and less. */
const giveWay = (px: number) => (px < 0 ? -18 * (1 - Math.exp(px / 70)) : px);

/** The sheet follows a finger; content that is too long for it scrolls first. */
export class SheetDrag {
  private grip: Grip | undefined;

  constructor(private readonly sheet: Sheet) {}

  touchStart(event: TouchEvent) {
    const [touch] = event.touches;

    if (touch && event.touches.length === 1) {
      this.start(touch.clientY, event);
    }
  }

  touchMove(event: TouchEvent) {
    const [touch] = event.touches;

    if (touch) {
      this.move(touch.clientY, event);
    }
  }

  /** A mouse leads the sheet by its handle, so text in it can be picked. */
  handle(down: PointerEvent) {
    if (down.pointerType === "touch" || down.pointerType === "pen") {
      return;
    }

    const listening = new AbortController();
    const { signal } = listening;
    const stop = (event: PointerEvent) => {
      listening.abort();
      void this.end(event);
    };
    this.start(down.clientY, down);
    addEventListener("pointermove", (event) => this.move(event.clientY, event), { signal });
    addEventListener("pointerup", (event) => this.move(event.clientY, event), { signal });
    addEventListener("pointerup", stop, { signal });
    addEventListener("pointercancel", stop, { signal });
  }

  async end(event: Event) {
    const { grip } = this;
    const parts = this.sheet.parts();
    this.grip = undefined;

    if (grip?.held === undefined || !parts) {
      return;
    }

    const { card, veil } = parts;
    grip.track.add(grip.lastY, event.timeStamp);
    const speed = grip.track.speed();
    const reach = grip.held + grip.lastY - grip.startY + speed * SPEED_REACH_MS;

    if (reach > heightOf(card) * CLOSE_SHARE) {
      this.sheet.close(speed);
      await nextTick();
    }

    if (this.sheet.opened()) {
      spring(card, { axis: "y", to: 0, speed, damping: 0.86 });
      card.style.transform = "";
      fade(veil, opacityOf(veil), 200);
    }
  }

  private start(y: number, event: Event) {
    if (!this.sheet.opened()) {
      return;
    }

    const body = event.target instanceof Element ? event.target.closest(".kit-sheet-body") : null;
    this.grip = { startY: y, lastY: y, body, track: new Track() };
    this.grip.track.add(y, event.timeStamp);
  }

  private move(y: number, event: Event) {
    const { grip } = this;
    const parts = this.sheet.parts();

    if (!grip || !parts) {
      return;
    }

    grip.track.add(y, event.timeStamp);
    grip.lastY = y;

    if (grip.held === undefined) {
      this.judge(grip, parts.card);
    }

    if (grip.held === undefined) {
      return;
    }

    if (event.cancelable) {
      event.preventDefault();
    }

    const px = giveWay(grip.held + y - grip.startY);
    put(parts.card, "y", px);
    dim(parts.veil, Math.max(0, Math.min(1, 1 - px / heightOf(parts.card))));
  }

  private judge(grip: Grip, card: HTMLElement) {
    const { body, lastY, startY } = grip;
    const way = lastY - startY;

    if (Math.abs(way) < JUDGE_PX) {
      return;
    }

    if (body && isLong(body) && (way < 0 || body.scrollTop > 0)) {
      this.grip = undefined;
    } else {
      grip.startY = lastY;
      grip.held = placeOf(card, "y");
    }
  }
}
