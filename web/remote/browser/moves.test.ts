import { LOOKS, onPhone } from "#browser/phone.ts";
import { full } from "#test/todo/sample.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";

/** Both lists come in one answer, then the stream ends. */
const list = { ...full, captured_utc: Math.floor(Date.now() / 1000) };
const LISTS = [list, { ...list, rev: list.rev + 1, questions: [] }]
  .map((data) => `event: todo\ndata: ${JSON.stringify(data)}\n\n`)
  .join("");

const noteMovements = () => {
  const run = Element.prototype.animate;

  Element.prototype.animate = function animate(way, timing) {
    const name = this.ariaHidden ? "copy" : (this as HTMLElement).dataset.move;
    window.name += ` ${name}`;

    return run.call(this, way, timing);
  };
};

async function answerOne(page: Page) {
  await page.getByText("snoozed on Mac").waitFor();
  await page.addInitScript(noteMovements);
  await page.route("**/api/stream", (route) => route.abort());
  await page.route(
    "**/api/stream",
    (route) => route.fulfill({ contentType: "text/event-stream", body: LISTS }),
    { times: 1 },
  );
  await page.reload();
  await page.locator('.todo-card[data-move="w-1"]').waitFor();
  await page.locator(".kit-page > [inert]").waitFor({ state: "detached" });

  const ran = await page.evaluate(() => window.name);
  assert.match(ran, /w-1.*s-3.*copy/);

  await page.getByText("Offline, as of").waitFor();
  assert.ok(await page.locator('[data-move="s-3"]').isVisible());
}

for (const look of ["ios", "android"] as const) {
  test(`${look}: rows travel when a question is answered and stay when the stream ends`, async () => {
    const browser = await LOOKS[look].engine.launch();
    const setting = { look, width: 390, colorScheme: "light", signedIn: true } as const;

    try {
      assert.deepEqual(await onPhone(browser, setting, answerOne), []);
    } finally {
      await browser.close();
    }
  });
}
