import { dim, fade, isCalm, opacityOf, placeOf, play, put, spring } from "#app/kit/spring.ts";

/** The page below goes this share of the way. */
const FOLLOW = 0.28;

export interface Layers {
  page: HTMLElement;
  below: HTMLElement | null;
  shade: HTMLElement | null;
}

export interface Standing {
  x: number;
  shade: number;
}

export const widthOf = (page: HTMLElement) => page.clientWidth || innerWidth;
const belowAt = (width: number, x: number) => FOLLOW * (x - width);

export const standingOf = ({ page, shade }: Layers): Standing => ({
  x: placeOf(page, "x"),
  shade: shade ? opacityOf(shade) : 0,
});

export function dragPage({ page, below, shade }: Layers, x: number) {
  const width = widthOf(page);
  put(page, "x", x);

  if (below) {
    put(below, "x", belowAt(width, x));
  }

  if (shade) {
    dim(shade, 1 - x / width);
  }
}

/** Android fades a page in and out where it stands. */
function fadePage(page: HTMLElement, opened: boolean) {
  const shown = { opacity: 1, transform: "translateY(0)" };

  if (opened) {
    play(page, [{ opacity: 0, transform: "translateY(4%)" }, shown], {
      duration: 260,
      easing: "cubic-bezier(0.05, 0.7, 0.1, 1)",
    });
  } else {
    play(page, [shown, { opacity: 0, transform: "translateY(3%)" }], { duration: 180 });
  }
}

interface Way {
  from: Standing;
  opened: boolean;
  /** Speed of the finger in px per ms. */
  speed: number;
}

function slidePage({ page, below }: Layers, { from, opened, speed }: Way) {
  const width = widthOf(page);
  const start = Math.min(width, from.x);
  const to = opened ? 0 : width;
  spring(page, { axis: "x", from: start, to, speed });
  page.style.transform = "";

  if (below) {
    const [first, last] = [belowAt(width, start), belowAt(width, to)];
    spring(below, { axis: "x", from: first, to: last, speed: speed * FOLLOW });
    below.style.transform = "";
  }
}

/** Moves a page from where it stood to the place that its class gives. */
export function movePage(layers: Layers, way: Way) {
  const { page, shade } = layers;
  const { from, opened, speed } = way;
  const isWhole = opened ? from.x > widthOf(page) - 1 : from.x < 1;

  if (shade) {
    fade(shade, from.shade, 300);
  }

  if (isWhole && speed === 0 && !isCalm() && page.closest(".k-material")) {
    fadePage(page, opened);
  } else {
    slidePage(layers, way);
  }
}
