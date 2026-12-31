import type { Page } from "playwright-core";

/** Names each tab that is cut off, covered or outside of the window. */
export const hiddenTabs = (page: Page) =>
  page.locator("nav button").evaluateAll((tabs) =>
    tabs
      .filter((tab) => {
        const { left, right, top, bottom } = tab.getBoundingClientRect();
        const gaps = [left, top, innerWidth - right, innerHeight - bottom];
        const points = [left + 4, (left + right) / 2, right - 4];

        const badge = tab.querySelector(".kit-count") ?? tab;
        const { left: start, right: end } = badge.getBoundingClientRect();
        gaps.push(tab.clientWidth + 1 - tab.scrollWidth, start - left, right - end);

        return (
          gaps.some((gap) => gap < 0) ||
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

/** Returns vertical offset in px of each visible row's chevron from the row's vertical midpoint. */
export const arrowOffsets = (page: Page) =>
  page.locator(".kit-row > button").evaluateAll((buttons) =>
    buttons
      .filter((button) => button.checkVisibility())
      .flatMap((button) => {
        const arrow = button.querySelector("svg.opacity-20");
        if (!arrow) {
          return [];
        }
        const row = button.getBoundingClientRect();
        const icon = arrow.getBoundingClientRect();

        return [Math.abs(icon.top + icon.height / 2 - (row.top + row.height / 2))];
      }),
  );

/** Checks that the picked row fills its parent card horizontally. */
export const pickedRowGap = (page: Page) =>
  page
    .locator('.kit-row > button[aria-current="true"]')
    .first()
    .evaluate((button) => {
      const card = button.closest(".k-list");
      if (!card) {
        throw new Error("the picked row has no card");
      }
      const row = button.getBoundingClientRect();
      const box = card.getBoundingClientRect();

      return Math.max(Math.abs(row.left - box.left), Math.abs(row.right - box.right));
    });

/** Returns the vertical centre difference in px between the GitHub label and its link. */
export const githubLineGap = (page: Page) =>
  page.locator(".kit-fact").evaluateAll((facts) => {
    const row = facts.find(
      (fact) =>
        fact.checkVisibility() && fact.querySelector("dt")?.textContent?.trim() === "GitHub",
    );
    const label = row?.querySelector("dt")?.getBoundingClientRect();
    const link = row?.querySelector("a")?.getBoundingClientRect();

    if (!label || !link) {
      return -1;
    }

    return Math.abs(label.top + label.height / 2 - (link.top + link.height / 2));
  });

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

/** Names each visible text of the screen that starts within `inset` px of the left window edge. */
export const underInset = (page: Page, inset: number) =>
  page.locator("main p, main h2, main .kit-banner").evaluateAll(
    (parts, edge) =>
      parts
        .filter((part) => {
          const text = document.createRange();
          text.selectNodeContents(part);

          return part.checkVisibility() && text.getBoundingClientRect().left < edge;
        })
        .map((part) => part.textContent.trim()),
    inset,
  );
