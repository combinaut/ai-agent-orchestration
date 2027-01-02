import {
  arrowOffsets,
  brightness,
  cutOff,
  githubLineGap,
  hiddenTabs,
  pickedRowGap,
  rootFilled,
} from "#browser/looks.ts";
import {
  isWide,
  leaveAndReturn,
  LOOKS,
  onPhone,
  settled,
  type Setting,
  topOf,
} from "#browser/phone.ts";
import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page, Route } from "playwright-core";

const SIZES = [
  { width: 390, height: 844 },
  { width: 820, height: 1180 },
  { width: 874, height: 402 },
];
const SCHEMES = ["light", "dark"] as const;

async function checkLook(page: Page, dark: boolean, headings = true) {
  const { backgrounds, titles } = await brightness(page);
  const right = (light: number) => (dark ? light < 0.3 : light > 0.7);

  assert.equal(await rootFilled(page), true);
  assert.ok(backgrounds.length > 0);
  assert.deepEqual(
    backgrounds.filter((light) => !right(light)),
    [],
  );
  assert.equal(titles.length > 0, headings);
  assert.deepEqual(titles.filter(right), []);
  assert.deepEqual(await cutOff(page), []);
}

async function openRow(page: Page, setting: Setting, screen: ScreenCheck) {
  const { colorScheme } = setting;
  await page.getByRole("button", { name: screen.row }).click();

  if (isWide(setting)) {
    await page
      .locator("section")
      .getByText(screen.wide ?? screen.detail, { exact: true })
      .waitFor();
    return;
  }

  if (screen.push) {
    const push = page.locator(".kit-push");
    await push.getByText(screen.detail, { exact: true }).waitFor();
    await settled(page);
    await checkLook(page, colorScheme === "dark");
    await push.locator("button.kit-push-back").click();
    await page.locator(".kit-push[inert]").waitFor({ state: "attached" });
    return;
  }

  const sheet = page.getByRole("dialog");
  await sheet.getByText(screen.detail, { exact: true }).click();
  await checkLook(page, colorScheme === "dark");
  await page.keyboard.press("Escape");
  await page.locator("[role=dialog][inert]").waitFor({ state: "attached" });
}

async function checkFrameDetails(page: Page, setting: Setting) {
  const offsets = await arrowOffsets(page);
  assert.ok(offsets.length > 0 && offsets.every((gap) => gap <= 3), `arrow gaps: ${offsets}`);

  if (setting.look === "ios") {
    const [view, tabs] = [
      await page.locator("main .k-page").first().boundingBox(),
      await page.locator("nav").boundingBox(),
    ];
    assert.ok(view && tabs && view.y + view.height >= tabs.y + tabs.height - 1);
  }

  if (isWide(setting)) {
    await page.getByRole("button", { name: /Keep the theme/ }).click();
    assert.ok((await pickedRowGap(page)) <= 2);
    const gap = await githubLineGap(page);
    assert.ok(gap >= 0 && gap <= 4, `GitHub label gap: ${gap}`);
  }
}

async function visitScreen(page: Page, setting: Setting, screen: ScreenCheck) {
  if (screen.viaMore && !isWide(setting)) {
    await page.locator("nav button").last().click();
    await page.getByRole("button", { name: new RegExp(`^${screen.tab}`) }).click();
  } else if (screen.tab) {
    await page.getByRole("button", { name: screen.tab, exact: true }).click();
  }

  await page.getByText(screen.ready).waitFor();
  await settled(page);
  await checkLook(page, setting.colorScheme === "dark");
  await openRow(page, setting, screen);

  if (screen.viaMore && !isWide(setting)) {
    await page.locator(".kit-push button.kit-push-back").click();
    await page
      .getByText("AI usage, Mac health, watchers")
      .or(page.getByText("Needs attention"))
      .first()
      .waitFor();
  }
}

interface ScreenCheck {
  tab?: string;
  viaMore?: boolean;
  push?: boolean;
  ready: string;
  row: RegExp;
  detail: string;
  /** The text beside the list, if it is another one. */
  wide?: string;
}

const SCREENS: ScreenCheck[] = [
  {
    ready: "1 for later",
    row: /date picker/,
    detail: "Most trips start later in the week, so the first free day saves a tap.",
  },
  {
    tab: "Agents",
    push: true,
    ready: "Other agents",
    row: /tide/,
    detail: "Codex · gpt-5.4",
    wide: "Worker of Harbor",
  },
  {
    tab: "PRs",
    push: true,
    ready: "Ready for you",
    row: /Keep the theme/,
    detail: "Open on GitHub",
  },
  {
    tab: "Machine",
    viaMore: true,
    ready: "Background watchers",
    row: /Swap/,
    detail: "Normal pressure",
  },
  {
    tab: "Safety",
    viaMore: true,
    ready: "Remote app is on",
    row: /Studio iPad/,
    detail: "2026-12-10",
  },
];

async function visitAllScreens(page: Page, setting: Setting) {
  await page.getByText("1 for later").waitFor();
  assert.equal(await page.locator("nav button").count(), isWide(setting) ? 5 : 4);
  assert.deepEqual(await hiddenTabs(page), []);
  const todo = page
    .locator("nav")
    .getByRole("button", { name: "To do has open items", exact: true });
  assert.ok(await todo.locator(".kit-alert-dot").isVisible());
  assert.equal(await page.locator("nav .kit-alert-dot").count(), isWide(setting) ? 1 : 2);
  await checkFrameDetails(page, setting);

  await SCREENS.reduce(
    (chain, screen) => chain.then(() => visitScreen(page, setting, screen)),
    Promise.resolve(),
  );
}

async function visitLargeText(page: Page) {
  await page.getByText("1 for later").waitFor();
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });
  assert.deepEqual(await hiddenTabs(page), []);
  assert.deepEqual(await cutOff(page), []);

  const last = page.getByText("1 for later");
  await last.scrollIntoViewIfNeeded();
  const [text, tabs] = [await last.boundingBox(), await page.locator("nav").boundingBox()];
  assert.ok(text && tabs && text.y + text.height <= tabs.y);
}

async function visitCalm(page: Page) {
  await page.getByText("All answered").waitFor();
  await checkLook(page, false);
  await page.getByRole("button", { name: /harbor/i }).click();
  await page.locator(".kit-push-open").getByRole("heading", { name: "Harbor" }).waitFor();
}

async function visitSignIn(page: Page, { colorScheme }: Setting) {
  const button = page.getByRole("button", { name: "Sign in" });
  await button.waitFor();
  const radius = await button.evaluate((el) => parseFloat(getComputedStyle(el).borderRadius));
  assert.ok(radius >= 20, `sign-in radius ${radius}`);

  await page.getByRole("button", { name: "Pair this device" }).click();
  await page.getByLabel("Pairing code").fill("ABCD");
  await checkLook(page, colorScheme === "dark", false);
}

const ROW = "date picker";

interface Return {
  name: string;
  answer: (route: Route) => Promise<void>;
  awayMs?: number;
  stream?: boolean;
  /** Rows on the page before the check has answered. */
  stays: boolean;
  shows: string;
  rows: boolean;
}

const RETURNS: Return[] = [
  {
    name: "a confirmed session",
    answer: (route) => route.continue(),
    stays: true,
    shows: "1 for later",
    rows: true,
  },
  {
    name: "an ended session",
    answer: (route) =>
      route.fulfill({ json: { signed_in: false, csrf: "t", seconds_left: 0, device: null } }),
    stays: true,
    shows: "Sign in with the passkey of this device.",
    rows: false,
  },
  {
    name: "no network",
    answer: (route) => route.abort(),
    stream: false,
    stays: true,
    shows: "Offline, as of",
    rows: true,
  },
  {
    name: "no network after the limit",
    answer: (route) => route.abort(),
    awayMs: 301_000,
    stays: false,
    shows: "The Mac does not answer.",
    rows: false,
  },
];

async function returnsTo(page: Page, { answer, awayMs = 0, stays, stream = true }: Return) {
  await page.getByText(ROW).first().waitFor();
  await page.setViewportSize({ width: 390, height: 500 });
  const last = page.getByText("1 for later");
  const topBefore = await topOf(last);
  await last.scrollIntoViewIfNeeded();
  const top = await topOf(last);
  assert.ok(top < topBefore);
  const { promise: held, resolve: release } = Promise.withResolvers<void>();
  await page.route("**/api/session", async (route) => {
    await held;
    await answer(route);
  });

  if (!stream) {
    await page.route("**/api/stream", (route) => route.abort());
  }

  const text = await leaveAndReturn(page, awayMs);
  assert.equal(text.includes(ROW), stays);
  assert.doesNotMatch(text, /Connecting…|Offline|Showing data from/);

  if (stays) {
    const moved = (await topOf(last)) - top;
    assert.ok(Math.abs(moved) <= 1, `the row moved by ${moved}`);
  }

  release();
}

const VISITS = [
  { name: "all five screens", signedIn: true, visit: visitAllScreens },
  { name: "sign-in", signedIn: false, visit: visitSignIn },
];
const PAGES = SIZES.flatMap(({ width, height }) =>
  SCHEMES.map((colorScheme) => ({ width, height, colorScheme })),
);

function testReturns(look: Setting["look"], browser: () => Browser) {
  const setting = { look, width: 390, colorScheme: "light", signedIn: true } as const;

  for (const visit of RETURNS) {
    const { name, shows, rows } = visit;

    test(`a simulated return from the back cache meets ${name}`, async () => {
      const faults = await onPhone(browser(), setting, async (page) => {
        await returnsTo(page, visit);
        await page.getByText(shows).first().waitFor();
        assert.equal((await page.getByText(ROW).count()) > 0, rows);
      });
      assert.deepEqual(
        faults.filter((fault) => !/api\/session|Failed to load resource/.test(fault)),
        [],
      );
    });
  }
}

const ADDRESSES = [
  { address: "/pair", signedIn: false, shows: "Pairing code", opens: "/pair" },
  { address: "/pair", signedIn: true, shows: "1 for later", opens: "/todo" },
  { address: "/agents", signedIn: true, shows: "Other agents", opens: "/agents" },
  { address: "/machine", signedIn: true, shows: "Background watchers", opens: "/machine" },
  { address: "/safety", signedIn: true, shows: "Remote app is on", opens: "/safety" },
];

function testAddresses(look: Setting["look"], browser: () => Browser) {
  for (const { address, signedIn, shows, opens } of ADDRESSES) {
    test(`${address} opens ${opens}, ${signedIn ? "signed in" : "signed out"}`, async () => {
      const setting = { look, width: 390, colorScheme: "light", signedIn, address } as const;
      const faults = await onPhone(browser(), setting, async (page) => {
        await page.getByText(shows).first().waitFor();
        assert.equal(new URL(page.url()).pathname, opens);
      });
      assert.deepEqual(faults, []);
    });
  }
}

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    before(async () => {
      browser = await LOOKS[look].engine.launch();
    });
    after(() => browser.close());

    for (const { width, height, colorScheme } of PAGES) {
      for (const { name, signedIn, visit } of VISITS) {
        const setting = { look, width, height, colorScheme, signedIn };

        test(`${name}, ${width} px, ${colorScheme}`, async () => {
          assert.deepEqual(await onPhone(browser, setting, (page) => visit(page, setting)), []);
        });
      }
    }

    testReturns(look, () => browser);
    testAddresses(look, () => browser);

    test("an empty list names who works and opens the page of that agent", async () => {
      const setting = { look, width: 390, colorScheme: "light", signedIn: true } as const;
      assert.deepEqual(await onPhone(browser, { ...setting, mode: "calm" }, visitCalm), []);
    });

    for (const size of SIZES) {
      test(`text at double size, ${size.width} px`, async () => {
        const setting = { look, ...size, colorScheme: "light", signedIn: true } as const;
        assert.deepEqual(await onPhone(browser, setting, visitLargeText), []);
      });
    }
  });
}
