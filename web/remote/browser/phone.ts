import { type DataMode, type Mac, serve } from "#browser/server.ts";
import { type Browser, chromium, type Locator, type Page, webkit } from "playwright-core";

export const LOOKS = {
  ios: { engine: webkit, userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X)" },
  android: { engine: chromium, userAgent: "Mozilla/5.0 (Linux; Android 16; Pixel 10)" },
} as const;

export interface Setting {
  look: keyof typeof LOOKS;
  width: number;
  height?: number;
  colorScheme: "light" | "dark";
  signedIn: boolean;
  mode?: DataMode;
  address?: string;
  /** Pixels of the screen per pixel of the page. */
  scale?: number;
}

/** The app shows a list and its detail side by side. */
export const isWide = ({ width, height = Infinity }: Pick<Setting, "width" | "height">) =>
  width >= 700 && height >= 500;

const viewportOf = ({ width, height = width < 700 ? 844 : 1180 }: Setting) => ({ width, height });

/** Runs `visit` on the built app and returns every blocked load, script error and console error. */
export async function onPhone(
  browser: Browser,
  setting: Setting,
  visit: (page: Page, mac: Mac) => Promise<void>,
): Promise<string[]> {
  const { look, colorScheme, signedIn, mode = "full", address = "/", scale = 2 } = setting;
  const server = await serve(signedIn, mode);
  const context = await browser.newContext({
    userAgent: LOOKS[look].userAgent,
    viewport: viewportOf(setting),
    deviceScaleFactor: scale,
    hasTouch: true,
    colorScheme,
  });

  try {
    const page = await context.newPage();
    const faults = await faultsOf(page);
    await page.goto(server.url + address);
    await visit(page, server);

    return faults;
  } finally {
    await context.close();
    server.close();
  }
}

async function faultsOf(page: Page) {
  const faults: string[] = [];
  page.setDefaultTimeout(5_000);
  page.on("pageerror", (error) => faults.push(error.message));
  page.on("console", (line) => line.type() === "error" && faults.push(line.text()));
  await page.exposeFunction("fault", (text: string) => faults.push(text));
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (event) => {
      Reflect.get(window, "fault")(`${event.violatedDirective} ${event.blockedURI}`);
    });
  });

  return faults;
}

/** Sends the events of the back cache by script, with the wall clock moved in between. */
export function leaveAndReturn(page: Page, awayMs: number) {
  return page.evaluate(async (ms) => {
    dispatchEvent(new PageTransitionEvent("pagehide", { persisted: true }));
    const now = Date.now() + ms;
    Date.now = () => now;
    dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true }));
    await Promise.resolve();

    return document.body.innerText;
  }, awayMs);
}

export const topOf = async (row: Locator) => (await row.boundingBox())?.y ?? NaN;

/** Moves the wall clock of the page, not its timers. */
export function skip(page: Page, ms: number) {
  return page.evaluate((by) => {
    const now = Date.now.bind(Date);
    Date.now = () => now() + by;
  }, ms);
}

/** Waits for every movement that has an end. */
export const settled = (page: Page) =>
  page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((one) => one.effect?.getComputedTiming().endTime !== Infinity)
        .map(({ finished }) => finished),
    ),
  );
