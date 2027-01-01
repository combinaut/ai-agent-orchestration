import { curve, isCalm } from "#app/kit/spring.ts";
import { getCurrentInstance, onBeforeUpdate, onUpdated } from "vue";

const MOVING = "[data-move]";
const TRAVEL = curve(0.42, 0.86, 0);

interface Seen {
  part: HTMLElement;
  box: DOMRect;
}

const nameOf = (part: HTMLElement) => part.dataset.move ?? "";

const partsOf = (page: Element) => [...page.querySelectorAll<HTMLElement>(MOVING)];

/**
 * Lets the rows of a list travel to their new place when the list changes. `data-move` names a
 * part, also when another element shows it; a part with `data-leaves` fades out when it goes.
 */
export function useMoves() {
  const instance = getCurrentInstance();
  let before = new Map<string, Seen>();
  const pageOf = () => (instance?.proxy?.$el as Node | undefined)?.parentElement;

  onBeforeUpdate(() => {
    const page = pageOf();
    before = page && !isCalm() ? lookAt(page) : new Map();
  });

  onUpdated(() => {
    const page = pageOf();

    if (page && before.size > 0) {
      showChange(page, before);
    }

    before = new Map();
  });
}

const lookAt = (page: Element) =>
  new Map<string, Seen>(
    partsOf(page).map((part) => [nameOf(part), { part, box: part.getBoundingClientRect() }]),
  );

function showChange(page: Element, before: Map<string, Seen>) {
  const now = lookAt(page);
  const shifts = new Map<Element, number>();

  for (const [name, seen] of now) {
    const was = before.get(name);

    if (was) {
      goOn(was, seen, shifts);
    } else {
      comeUp(seen.part);
    }
  }

  for (const [name, seen] of before) {
    if (!now.has(name) && "leaves" in seen.part.dataset && seen.box.height > 0) {
      leave(page, seen);
    }
  }
}

/** A part inside another one travels only the rest of the way. */
function goOn(was: Seen, { part, box }: Seen, shifts: Map<Element, number>) {
  const shift = was.box.top - box.top;
  const outer = part.parentElement?.closest(MOVING);
  shifts.set(part, shift);
  travel(part, shift - ((outer && shifts.get(outer)) ?? 0));

  if (was.part !== part) {
    part.animate([{ opacity: 0.2 }, { opacity: 1 }], 260);
  }
}

function travel(part: Element, from: number) {
  if (Math.abs(from) > 0.5) {
    part.animate([{ transform: `translateY(${from}px)` }, { transform: "translateY(0)" }], {
      ...TRAVEL,
      composite: "add",
    });
  }
}

function comeUp(part: Element) {
  part.animate(
    [
      { opacity: 0, transform: "scale(0.96)" },
      { opacity: 1, transform: "none" },
    ],
    { ...TRAVEL, delay: 60, fill: "backwards" },
  );
}

/** Shows a copy of a part that is gone, until it has faded. */
function leave(page: Element, { part, box }: Seen) {
  const copy = part.cloneNode(true) as HTMLElement;
  const base = page.getBoundingClientRect();
  delete copy.dataset.move;
  copy.inert = true;
  copy.setAttribute("aria-hidden", "true");
  Object.assign(copy.style, {
    position: "absolute",
    margin: "0",
    pointerEvents: "none",
    left: `${box.left - base.left}px`,
    top: `${box.top - base.top + page.scrollTop}px`,
    width: `${box.width}px`,
    height: `${box.height}px`,
  });
  page.append(copy);
  const going = copy.animate(
    [
      { opacity: 1, transform: "none" },
      { opacity: 0, transform: "scale(0.94)" },
    ],
    { duration: 200, easing: "ease-out" },
  );
  const remove = () => copy.remove();
  going.addEventListener("finish", remove);
  going.addEventListener("cancel", remove);
}
