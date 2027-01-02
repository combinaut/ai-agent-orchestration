import { settled } from "#browser/phone.ts";
import type { Locator, Page } from "playwright-core";

/** Names each tab that is cut off, covered or outside of the window. */
export const hiddenTabs = (page: Page) =>
  page.locator("nav button").evaluateAll((tabs) => {
    if (tabs.length === 0) {
      return ["no tab to measure"];
    }

    return tabs
      .filter((tab) => {
        const { left, right, top, bottom } = tab.getBoundingClientRect();
        const gaps = [left, top, innerWidth - right, innerHeight - bottom];
        const points = [left + 4, (left + right) / 2, right - 4];

        const dot = tab.querySelector(".kit-alert-dot") ?? tab;
        const { left: start, right: end } = dot.getBoundingClientRect();
        gaps.push(tab.clientWidth + 1 - tab.scrollWidth, start - left, right - end);

        return (
          gaps.some((gap) => gap < 0) ||
          points.some((x) => !tab.contains(document.elementFromPoint(x, (top + bottom) / 2)))
        );
      })
      .map((tab) => tab.textContent);
  });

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

/** Checks that html, body, and the visible page share a non-transparent surface color. */
export const rootFilled = (page: Page) =>
  page.evaluate(() => {
    const html = getComputedStyle(document.documentElement).backgroundColor;
    const body = getComputedStyle(document.body).backgroundColor;
    const sheetOpen = document.documentElement.classList.contains("kit-sheet-open");

    if (sheetOpen) {
      return html === body && html !== "rgba(0, 0, 0, 0)";
    }

    const pageEl = document.querySelector(".k-page");
    const pageBg = pageEl ? getComputedStyle(pageEl).backgroundColor : body;

    return html === body && body === pageBg && html !== "rgba(0, 0, 0, 0)";
  });

/** The brightness from 0 to 1 of each large part's background color, and of each h2's text color. */
export const brightness = (page: Page) =>
  page.evaluate(() => {
    const brush = new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true });
    if (!brush) {
      throw new Error("no canvas");
    }
    const measure = (color: string) => {
      brush.clearRect(0, 0, 1, 1);
      brush.fillStyle = color;
      brush.fillRect(0, 0, 1, 1);
      const [red = 0, green = 0, blue = 0, alpha = 0] = brush.getImageData(0, 0, 1, 1).data;
      return { light: (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255, alpha };
    };
    const open = document.documentElement.classList.contains("kit-sheet-open");
    const shown = [...document.querySelectorAll("#app *")].filter(
      (part) => part.checkVisibility() && !part.closest("[inert], .k-button, .todo-btn"),
    );
    const large = shown.filter(
      (p) => p.clientWidth * p.clientHeight > 20_000 && !(open && p.matches(".kit-app")),
    );
    const parts = open ? large : [...large, document.documentElement, document.body];
    const backgrounds = parts
      .map((p) => measure(getComputedStyle(p).backgroundColor))
      .filter(({ alpha }) => alpha > 200)
      .map(({ light }) => light);
    const titles = shown
      .filter((p) => p.matches("h2, .todo-title"))
      .map((p) => measure(getComputedStyle(p).color).light);
    return { backgrounds, titles };
  });

/** Names each visible text of the screen that starts within `inset` px of the left window edge. */
export const underInset = (page: Page, inset: number) =>
  page.locator("main p, main h2, main .kit-banner").evaluateAll((parts, edge) => {
    if (!parts.some((part) => part.checkVisibility())) {
      return ["no text to measure"];
    }

    return parts
      .filter((part) => {
        const text = document.createRange();
        text.selectNodeContents(part);

        const isShown = part.checkVisibility() && !part.closest("[inert]");

        return isShown && text.getBoundingClientRect().left < edge;
      })
      .map((part) => part.textContent.trim());
  }, inset);

const linear = (part: number) =>
  part <= 10 ? part / 3294.6 : ((part / 255 + 0.055) / 1.055) ** 2.4;

/** Returns the red, green, blue and alpha values of every drawn pixel of the element. */
async function pixelsOf(page: Page, element: Locator) {
  await settled(page);
  const picture = await element.screenshot();
  const reader = await page.context().newPage();

  return reader.evaluate(async (base64) => {
    const bytes = Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
    const canvas = new OffscreenCanvas(image.width, image.height).getContext("2d");
    canvas?.drawImage(image, 0, 0);

    return [...(canvas?.getImageData(0, 0, image.width, image.height).data ?? [])];
  }, picture.toString("base64"));
}

/** Returns the highest contrast of any drawn pixel against the element's most frequent luminance. */
export async function drawnContrast(page: Page, element: Locator) {
  const parts = await pixelsOf(page, element);
  const counts = new Map<number, number>();

  for (let at = 0; at < parts.length; at += 4) {
    const [red = 0, green = 0, blue = 0] = parts.slice(at, at + 3).map(linear);
    const light = 0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05;
    counts.set(light, (counts.get(light) ?? 0) + 1);
  }
  const [ground = 1] = [...counts.keys()].toSorted(
    (a, b) => (counts.get(b) ?? 0) - (counts.get(a) ?? 0),
  );

  return Math.max(...[...counts.keys()].map((light) => Math.max(light / ground, ground / light)));
}
