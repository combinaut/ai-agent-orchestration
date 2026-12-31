type Axis = "x" | "y";

interface Move {
  axis: Axis;
  /** Where the part comes to rest, in px. */
  to: number;
  /** Where it starts, in px: without it, where it stands now. */
  from?: number;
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
export const isCalm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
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
export function placeOf(part: Element, axis: Axis) {
  const { transform } = getComputedStyle(part);
  const numbers = /^matrix\((.+)\)$/.exec(transform)?.[1]?.split(",").map(Number);

  return numbers?.[axis === "x" ? 4 : 5] ?? 0;
}

/** One movement at a time for each part. */
export function play(part: Element, way: Keyframe[], timing: KeyframeAnimationOptions) {
  running.get(part)?.cancel();
  running.set(part, part.animate(way, timing));
}

/** Puts a part under the finger. */
export function put(part: HTMLElement, axis: Axis, px: number) {
  running.get(part)?.cancel();
  part.style.transform = place(axis, px);
}

export const opacityOf = (part: Element) => Number(getComputedStyle(part).opacity);

/** Sets how strong a part shows under the finger. */
export function dim(part: HTMLElement, opacity: number) {
  running.get(part)?.cancel();
  part.style.opacity = String(opacity);
}

/** Fades from an opacity to the one that the CSS gives. */
export function fade(part: HTMLElement, from: number, duration: number) {
  running.get(part)?.cancel();
  part.style.opacity = "";
  play(part, [{ opacity: from }, { opacity: opacityOf(part) }], { duration, easing: "ease-out" });
}

/** Moves a part to its place and leaves that place in its style. */
export function spring(part: HTMLElement, move: Move) {
  const { axis, to, from = placeOf(part, axis), speed = 0, response = 0.38, damping = 1 } = move;
  put(part, axis, to);
  const gap = from - to;

  if (Math.abs(gap) < 0.5) {
    return;
  }

  if (isCalm()) {
    play(part, [{ opacity: 0.3 }, { opacity: 1 }], { duration: 140 });
    return;
  }

  const startSpeed = Math.max(-30, Math.min(30, (speed * 1000) / gap));
  const way = [{ transform: place(axis, from) }, { transform: place(axis, to) }];
  play(part, way, curve(response, damping, startSpeed));
}
