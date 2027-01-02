import type { Mac } from "#browser/server.ts";
import { LOOKS, onPhone, settled } from "#browser/phone.ts";
import assert from "node:assert/strict";
import { test, describe, before, after } from "node:test";
import type { Browser, Page } from "playwright-core";

async function open(page: Page) {
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await page.getByText("Checking the landscape layout…").waitFor();
  await settled(page);
}
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const file = { name: "Coast guide.pdf", mimeType: "application/pdf", buffer: Buffer.from("hello") };
const pick = (page: Page, n = 1) =>
  page
    .locator("input[type=file]")
    .last()
    .setInputFiles(Array.from({ length: n }, () => file));
const send = (page: Page) => button(page, "Send");
const box = (page: Page) => page.getByRole("textbox");
const add = (page: Page) => button(page, "Add attachment");

async function choose(page: Page, name: string) {
  const choice = button(page, name);
  const [dialog] = await Promise.all([page.waitForEvent("filechooser"), choice.tap()]);
  assert.equal(dialog.isMultiple(), name !== "Camera");
  assert.equal(
    await dialog.element().getAttribute("capture"),
    name === "Camera" ? "environment" : null,
  );
  assert.equal(
    await dialog.element().getAttribute("accept"),
    name === "Files" ? null : "image/*,video/*",
  );
  await dialog.setFiles([]);
  await add(page).tap();
}

const submit = (page: Page) =>
  page.evaluate(() => document.querySelector<HTMLFormElement>(".chat-say")?.requestSubmit());

async function twoTabs(page: Page, mac: Mac) {
  await add(page).waitFor();
  await pick(page);
  await page.locator("progress[value='100']").waitFor();
  const other = await page.context().newPage();
  await other.goto(new URL("/", page.url()).href);
  await open(other);
  await other.locator("progress[value='100']").waitFor();
  await Promise.all([submit(page), submit(other)]);
  await page.locator(".chat-sent").getByText("Sent", { exact: true }).waitFor();
  await other.locator(".chat-sent").getByText("Sent", { exact: true }).waitFor();
  assert.equal(await page.locator(".chat-sent").count(), 1);
  assert.equal(mac.chat.inbox.rows.size, 1);
  assert.equal(new Set(mac.chat.inbox.sends.map((s) => s.id)).size, 1);
}

const cases: Record<string, (page: Page) => Promise<void>> = {
  "a lost upload checks before retry, then missing files return to the draft": async (page) => {
    await add(page).waitFor();
    const calls: string[] = [];
    await page.route("**/api/chat/upload", async (route) => {
      const h = route.request().headers();
      calls.push(h["x-operation"] ?? "");
      if (calls.length === 1) {
        return route.abort();
      }
      return route.fallback();
    });
    await box(page).fill("Remember me");
    await pick(page);
    await button(page, "Retry").tap();
    await page.route("**/api/chat/send", (route) =>
      route.fulfill({ status: 409, json: { missing: route.request().postDataJSON().files } }),
    );
    await send(page).tap();
    await page.getByText("File missing").waitFor();
    assert.equal(await box(page).inputValue(), "Remember me");
    assert.deepEqual(calls, ["upload", "check", "upload"]);
  },
  "remove aborts an active upload and releases its slot": async (page) => {
    await add(page).waitFor();
    const calls: string[] = [];
    let release!: () => void;
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route("**/api/chat/upload", async (route) => {
      const op = route.request().headers()["x-operation"] ?? "";
      calls.push(op);
      if (calls.length === 1) {
        await held;
      }
      await route.fallback();
    });
    const started = page.waitForRequest("**/api/chat/upload");
    await pick(page, 2);
    await started;
    try {
      await page
        .getByRole("button", { name: /Remove/ })
        .first()
        .tap();
      await page.locator(".chat-strip progress[value='100']").waitFor();
      assert.deepEqual(calls, ["upload", "cancel", "upload"]);
    } finally {
      release();
    }
  },
  "a Mac without uploads keeps text delivery": async (page) => {
    await page.route("**/api/chat/upload", (route) => route.fulfill({ status: 404 }));
    await page.reload();
    await open(page);
    await box(page).fill("Still here");
    await send(page).tap();
    await page.locator(".chat-sent").getByText("Sent", { exact: true }).waitFor();
    assert.equal(await add(page).count(), 0);
  },
  "pickers open from plus and dismiss outside": async (page) => {
    await add(page).tap();
    await choose(page, "Camera");
    await choose(page, "Photos");
    await choose(page, "Files");
    await box(page).tap();
    await button(page, "Files").waitFor({ state: "hidden" });
  },
  "eight picks admit four and send files alone in order": async (page) => {
    await add(page).waitFor();
    await pick(page, 8);
    await page.getByText(/4 files/).waitFor();
    await page.waitForFunction(
      () => document.querySelectorAll(".chat-strip progress[value='100']").length === 4,
    );
    const pending = page.waitForRequest("**/api/chat/send");
    await send(page).tap();
    const body = (await pending).postDataJSON();
    assert.equal(body.text, "");
    assert.equal(new Set(body.files).size, 4);
    await page.locator(".chat-sent").getByText("Sent", { exact: true }).waitFor();
    assert.equal(await page.locator(".chat-sent").getByText(file.name).count(), 4);
  },
  "mixed paste keeps text and uploads the picture once": async (page) => {
    await add(page).waitFor();
    await box(page).fill("See ");
    await box(page).evaluate((el) => {
      const data = new DataTransfer();
      data.setData("text/plain", "this");
      data.items.add(new File(["png"], "sea.png", { type: "image/png" }));
      el.dispatchEvent(
        new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }),
      );
    });
    await page.getByText("sea.png").waitFor();
    assert.equal(await box(page).inputValue(), "See this");
    await send(page).tap();
    await page.locator(".chat-sent").getByText("sea.png").waitFor();
  },
};

async function uploads(page: Page, look: string) {
  const ready = new Map<string, number>();
  await page.context().route("**/api/chat/upload", async (route) => {
    const req = route.request(),
      h = req.headers(),
      id = h["x-file-id"] ?? "",
      op = h["x-operation"];
    assert.ok(h["x-csrf"]);
    if (op === "cancel") {
      ready.delete(id);
      return route.fulfill({ status: 204 });
    }
    if (op === "upload") {
      if (look === "android") {
        assert.equal(req.postDataBuffer()?.length, Number(h["x-file-size"]));
      }
      ready.set(id, Number(h["x-file-size"]));
    }
    await route.fulfill(ready.has(id) ? { json: { id, size: ready.get(id) } } : { status: 404 });
  });
}

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    before(async () => void (browser = await LOOKS[look].engine.launch()));
    after(() => browser.close());
    const run = (visit: (page: Page, mac: Mac) => Promise<void>) =>
      onPhone(
        browser,
        { look, width: 393, signedIn: true, colorScheme: "dark" },
        async (page, mac) => {
          await uploads(page, look);
          await open(page);
          await visit(page, mac);
        },
      );
    test("two tabs send a single attachment draft once", async () => {
      await run(twoTabs);
    });
    for (const [name, visit] of Object.entries(cases)) {
      test(name, async () => {
        const faults = await run(visit);
        assert.deepEqual(
          faults.filter((line) => !line.includes("Failed to load resource")),
          [],
        );
      });
    }
  });
}
