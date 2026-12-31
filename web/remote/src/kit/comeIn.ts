import { isCalm } from "#app/kit/spring.ts";

/** The page of a tab that was just picked comes in. */
export function comeIn(page: Element | null | undefined) {
  if (!isCalm()) {
    page?.animate(
      [
        { opacity: 0.2, transform: "scale(0.985)" },
        { opacity: 1, transform: "scale(1)" },
      ],
      { duration: 200, easing: "ease-out" },
    );
  }
}
