type Axis = "x" | "y";

interface Move {
  axis: Axis;
  /** Where the part comes to rest, in px. */
  to: number;
  /** Speed of the finger in px per ms. */
  speed?: number;
  /** Seconds of one swing. */
  response?: number;
  /** 1 stops without a swing past the end. */
  damping?: number;
}

const STEPS = 44;
const STILL = 0.0012;
const LONGEST_S = 1.6;
const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const running = new WeakMap<Element, Animation>();
const place = (axis: Axis, px: number) => `translate${axis.toUpperCase()}(${px}px)`;

/** The way of a spring as an easing that needs no script while it runs. */
export function curve(response: number, damping: number, startSpeed: number) {
  const pull = (2 * Math.PI) / response;
  const swing = pull * Math.sqrt(Math.max(0, 1 - damping * damping));
  const rest = (t: number) =>
    damping >= 1
      ? Math.exp(-pull * t) * (1 + (startSpeed + pull) * t)
      : Math.exp(-damping * pull * t) *
        (Math.cos(swing * t) + ((startSpeed + damping * pull) / swing) * Math.sin(swing * t));
  let end = 0.12;

  while (end < LONGEST_S && (Math.abs(rest(end)) > STILL || Math.abs(rest(end + 0.03)) > STILL)) {
    end += 0.02;
  }

  const points = Array.from({ length: STEPS + 1 }, (_, step) => {
    if (step === 0 || step === STEPS) {
      return step / STEPS;
    }

    return (1 - rest((end * step) / STEPS)).toFixed(4);
  });

  return { duration: end * 1000, easing: `linear(${points.join(",")})` };
}

/** Where a part stands on the screen, also in the middle of a movement. */
function placeOf(part: Element, axis: Axis) {
  const { transform } = getComputedStyle(part);
  const numbers = /^matrix\((.+)\)$/.exec(transform)?.[1]?.split(",").map(Number);

  return numbers?.[axis === "x" ? 4 : 5] ?? 0;
}

/** Puts a part under the finger. */
export function put(part: HTMLElement, axis: Axis, px: number) {
  running.get(part)?.cancel();
  part.style.transform = place(axis, px);
}

/** Moves a part from where it is now. */
export function spring(part: HTMLElement, move: Move) {
  const { axis, to, speed = 0, response = 0.38, damping = 1 } = move;
  const from = placeOf(part, axis);
  put(part, axis, to);
  const gap = from - to;

  if (Math.abs(gap) < 0.5 || calm()) {
    return;
  }

  const startSpeed = Math.max(-30, Math.min(30, (speed * 1000) / gap));
  const way = [{ transform: place(axis, from) }, { transform: place(axis, to) }];
  running.set(part, part.animate(way, curve(response, damping, startSpeed)));
}
