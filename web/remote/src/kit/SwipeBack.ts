import { dragPage, type Layers, movePage, standingOf, widthOf } from "#app/kit/pageMove.ts";
import { placeOf } from "#app/kit/spring.ts";
import { Track } from "#app/kit/Track.ts";
import { nextTick } from "vue";

const JUDGE_PX = 9;
/** Safari starts its own way back in this strip. */
const SAFARI_EDGE_PX = 14;
const CLOSE_SHARE = 0.45;
const SPEED_REACH_MS = 180;

interface Finger {
  id: number;
  startX: number;
  startY: number;
  /** Where the page stood when the finger took it. */
  held?: number;
  track: Track;
}

interface Page {
  opened: () => boolean;
  layers: () => Layers | undefined;
  close: (speed: number) => void;
}

/** Keeps the back swipe of Safari off the page. */
export function keepEdge(event: TouchEvent) {
  const isAtEdge = (event.touches[0]?.clientX ?? SAFARI_EDGE_PX) < SAFARI_EDGE_PX;

  if (isAtEdge && event.target instanceof Element && !event.target.closest("button")) {
    event.preventDefault();
  }
}

/** Code and diffs that are wider than the page move by themselves. */
function isSideways({ target }: PointerEvent) {
  const part = target instanceof Element ? target.closest(".kit-sideways") : null;

  return part !== null && part.scrollWidth > part.clientWidth;
}

/** The page follows a finger to the right, from anywhere on it. */
export class SwipeBack {
  private finger: Finger | undefined;

  constructor(private readonly page: Page) {}

  down(event: PointerEvent) {
    if (this.page.opened() && event.isPrimary && !isSideways(event)) {
      const { pointerId: id, clientX: startX, clientY: startY } = event;
      this.finger = { id, startX, startY, track: new Track() };
      this.finger.track.add(startX, event.timeStamp);
    }
  }

  move(event: PointerEvent) {
    const { finger } = this;
    const layers = this.page.layers();

    if (event.pointerId !== finger?.id || !layers) {
      return;
    }

    finger.track.add(event.clientX, event.timeStamp);

    if (finger.held === undefined) {
      this.judge(finger, event, layers.page);
    }

    if (finger.held !== undefined) {
      const x = finger.held + event.clientX - finger.startX;
      dragPage(layers, Math.max(0, Math.min(widthOf(layers.page), x)));
    }
  }

  async up(event: PointerEvent) {
    const { finger } = this;

    if (event.pointerId === finger?.id) {
      this.finger = undefined;
      await this.letGo(finger, event);
    }
  }

  private async letGo(finger: Finger, event: PointerEvent) {
    const layers = this.page.layers();

    if (finger.held === undefined || !layers) {
      return;
    }

    finger.track.add(event.clientX, event.timeStamp);
    const speed = event.type === "pointerup" ? finger.track.speed() : 0;
    const reach = finger.held + event.clientX - finger.startX + speed * SPEED_REACH_MS;

    if (event.type === "pointerup" && reach > widthOf(layers.page) * CLOSE_SHARE) {
      this.page.close(speed);
      await nextTick();
    }

    if (this.page.opened()) {
      movePage(layers, { from: standingOf(layers), opened: true, speed });
    }
  }

  /** The first px decide: to the right it is a swipe, else the finger is let go. */
  private judge(finger: Finger, event: PointerEvent, page: HTMLElement) {
    const dx = event.clientX - finger.startX;
    const dy = event.clientY - finger.startY;

    if (Math.hypot(dx, dy) < JUDGE_PX) {
      return;
    }

    if (dx <= 0 || dx < Math.abs(dy) * 1.15) {
      this.finger = undefined;
    } else {
      finger.held = placeOf(page, "x");
      page.setPointerCapture(event.pointerId);
    }
  }
}
