import { onScopeDispose } from "vue";

const LIGHT_SURFACE = "#f2f3f7";
const LIGHT_DIMMED = "#a5a5a8";
const OPEN = "kit-sheet-open";

const parts = () => [
  document.documentElement,
  document.body,
  ...document.querySelectorAll<HTMLElement>("#app, .kit-app"),
];

/** Safari paints its edges anew only when these styles change. */
function paint() {
  const root = document.documentElement;
  root.style.backgroundColor = "";
  const ground = getComputedStyle(root).backgroundColor;
  const color = root.classList.contains(OPEN) ? `color-mix(in srgb, #000 32%, ${ground})` : ground;

  for (const part of parts()) {
    part.style.backgroundColor = color;
  }
}

/** Gives the edges of the browser the color of the page under an open sheet. */
export function dimEdges(dimmed: boolean) {
  document.documentElement.classList.toggle(OPEN, dimmed);
  paint();
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"][media*="light"]');

  if (meta) {
    const next = meta.cloneNode(false) as HTMLMetaElement;
    next.content = dimmed ? LIGHT_DIMMED : LIGHT_SURFACE;
    meta.replaceWith(next);
  }
}

/** Keeps the edges in the colors of a phone that turns light or dark. */
export function useEdges() {
  const dark = matchMedia("(prefers-color-scheme: dark)");
  dark.addEventListener("change", paint);
  onScopeDispose(() => dark.removeEventListener("change", paint));
}
