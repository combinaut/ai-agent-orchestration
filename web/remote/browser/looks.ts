import type { Page } from "playwright-core";

/** Names each tab that is cut off, covered or outside of the window. */
export const hiddenTabs = (page: Page) =>
  page.locator("nav button").evaluateAll((tabs) =>
    tabs
      .filter((tab) => {
        const { left, right, top, bottom } = tab.getBoundingClientRect();
        const inside = left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight;
        const points = [left + 4, (left + right) / 2, right - 4];

        return (
          !inside ||
          tab.scrollWidth > tab.clientWidth + 1 ||
          points.some((x) => !tab.contains(document.elementFromPoint(x, (top + bottom) / 2)))
        );
      })
      .map((tab) => tab.textContent),
  );

/** Names each visible part that runs off the side of the window. */
export const cutOff = (page: Page) =>
  page.locator("#app *").evaluateAll((parts) =>
    parts
      .filter((part) => part.checkVisibility() && !part.closest("[inert]"))
      .filter((part) => {
        const { left, right, width } = part.getBoundingClientRect();
        const inert = getComputedStyle(part).pointerEvents === "none";

        return width > 0 && !inert && (left < -1 || right > innerWidth + 1);
      })
      .map((part) => part.outerHTML.slice(0, 160)),
  );

/** The brightness from 0 to 1 of the painted background behind each large part, and of its text. */
export const brightness = (page: Page) =>
  page.evaluate(() => {
    const canvas = new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true });

    if (!canvas) {
      throw new Error("no canvas");
    }

    const brush = canvas;

    function measure(color: string) {
      brush.clearRect(0, 0, 1, 1);
      brush.fillStyle = color;
      brush.fillRect(0, 0, 1, 1);
      const [red = 0, green = 0, blue = 0, alpha = 0] = brush.getImageData(0, 0, 1, 1).data;

      return { light: (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255, alpha };
    }

    const shown = [...document.querySelectorAll("#app *")].filter(
      (part) => part.checkVisibility() && !part.closest("[inert]"),
    );
    const large = shown.filter((part) => part.clientWidth * part.clientHeight > 20_000);

    return {
      backgrounds: large
        .map((part) => measure(getComputedStyle(part).backgroundColor))
        .filter(({ alpha }) => alpha > 200)
        .map(({ light }) => light),
      titles: shown
        .filter((part) => part.matches("h2"))
        .map((part) => measure(getComputedStyle(part).color).light),
    };
  });
