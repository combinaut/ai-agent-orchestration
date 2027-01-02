import { readFile } from "node:fs/promises";
import { buffer } from "node:stream/consumers";
import { full } from "#test/agents/sample.ts";
import type { Mac } from "#browser/server.ts";
import { LOOKS, onPhone, settled, type Setting } from "#browser/phone.ts";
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
  await page.locator(".chat-say-send:enabled").waitFor();
  const other = await page.context().newPage();
  await other.goto(new URL("/", page.url()).href);
  await open(other);
  await other.locator(".chat-say-send:enabled").waitFor();
  await Promise.all([submit(page), submit(other)]);
  await page.locator(".chat-sent").getByText("Sent", { exact: true }).waitFor();
  await other.locator(".chat-sent").getByText("Sent", { exact: true }).waitFor();
  assert.equal(await page.locator(".chat-sent").count(), 1);
  assert.equal(mac.chat.inbox.rows.size, 1);
  assert.equal(new Set(mac.chat.inbox.sends.map((s) => s.id)).size, 1);
}

async function renew(page: Page, mac: Mac) {
  const next = page.waitForResponse((r) => r.url().endsWith("/api/chat") && r.status() === 204);
  mac.chat.drop();
  await next;
}

async function oldMessage(page: Page, mac: Mac) {
  await page.evaluate((seat) => {
    const message = {
      seat,
      id: crypto.randomUUID(),
      text: "old words",
      files: [{ id: crypto.randomUUID(), name: "old.png", size: 1, video: false, ready: true }],
      state: "not_sent",
      why: "expired",
      waits: null,
      again: false,
      at: 0,
      next: 0,
      tries: 0,
    };
    localStorage.setItem("orch-messages", JSON.stringify({ messages: [message] }));
    dispatchEvent(new StorageEvent("storage", { key: "orch-messages" }));
  }, mac.chat.seat);
}

const refused = (status: number) => async (page: Page, mac: Mac) => {
  await add(page).waitFor();
  await box(page).fill("new words");
  await pick(page);
  await page.locator(".chat-say-send:enabled").waitFor();
  await oldMessage(page, mac);
  await page.route("**/api/chat/send", (route) =>
    route.fulfill({ status, json: { missing: route.request().postDataJSON().files } }),
  );
  await button(page, "Send again").tap();
  await page.locator(".chat-say-notice:not(:empty)").waitFor({ timeout: 3000 });
  assert.equal(await box(page).inputValue(), "new words");
  assert.equal(await page.locator(".chat-say strong").innerText(), file.name);
  assert.equal(await page.locator(".chat-sent strong").innerText(), "old.png");
  assert.match(await page.locator(".chat-sent").innerText(), /Not sent/);
};

async function layout(page: Page) {
  await add(page).waitFor();
  const area = page.locator(".k-page:has(> .chat)");
  const initial = await area.boundingBox();
  await pick(page);
  await page.locator(".chat-say-send:enabled").waitFor();
  await settled(page);
  const strip = await page.locator(".chat-strip").boundingBox();
  const current = await area.boundingBox();
  assert.ok(
    initial && current && strip && initial.width === current.width && initial.x === current.x,
  );
  const last = await page.locator(".chat [data-item]").last().boundingBox();
  assert.ok(last && last.y + last.height <= strip.y, JSON.stringify({ strip, last }));
  await area.evaluate((el) => el.scrollTo(0, 120));
  const jump = button(page, "Jump to now");
  await jump.waitFor();
  const rect = await jump.boundingBox();
  assert.ok(rect && rect.y + rect.height <= strip.y, JSON.stringify({ strip, rect }));
  await jump.tap();
  await jump.waitFor({ state: "hidden" });
}

async function holdUpload(page: Page) {
  await add(page).waitFor();
  const started = page.waitForRequest("**/api/chat/upload");
  await page.route("**/api/chat/upload", () => {}, { times: 1 });
  await pick(page);
  return started;
}

async function retryStopped(page: Page) {
  await page.getByText("Upload stopped").waitFor({ timeout: 2000 });
  await button(page, "Retry").tap();
  await page.locator(".chat-say-send:enabled").waitFor();
}

async function picture(page: Page, width = 420, height = 300) {
  return Buffer.from(
    await page.evaluate(
      (size) => {
        const canvas = document.createElement("canvas");
        canvas.width = size.width;
        canvas.height = size.height;
        const ctx = canvas.getContext("2d") as CanvasRenderingContext2D;
        ctx.fillStyle = "#5194ab";
        ctx.fillRect(0, 0, size.width, size.height);
        return canvas.toDataURL("image/jpeg").split(",")[1] ?? "";
      },
      { width, height },
    ),
    "base64",
  );
}

async function historyOf(page: Page, mac: Mac, total: number) {
  await page.evaluate(
    ({ seat, count, anchor }) => {
      const messages = Array.from({ length: count }, (_, i) => ({
        id: crypto.randomUUID(),
        seat,
        text: "View " + i,
        after: anchor,
        state: "read",
        at: 1,
        next: 0,
        tries: 0,
        again: false,
        waits: null,
        why: null,
        files: [
          { id: crypto.randomUUID(), name: "Pier.jpg", size: 1234, ready: true, video: false },
        ],
      }));
      localStorage.setItem("orch-messages", JSON.stringify({ messages }));
      dispatchEvent(new StorageEvent("storage", { key: "orch-messages" }));
    },
    { seat: mac.chat.seat, count: total, anchor: mac.chat.page.items.at(-1)?.id },
  );
}

function filesOf(page: Page, requested: string[]) {
  return page.evaluate((ids: string[]) => {
    const rows = JSON.parse(localStorage.getItem("orch-messages") ?? "{}").messages;
    return ids.map((id) => ({
      id,
      files: rows
        .find((r: { id: string }) => r.id === id)
        .files.map((f: { id: string; name: string; size: number }) => ({
          id: f.id,
          name: f.name,
          size: f.size,
          kind: f.name.split(".").pop(),
          preview: true,
          gone: false,
        })),
    }));
  }, requested);
}
async function previews(page: Page, gate: Promise<void>, jpeg: Buffer) {
  const calls: { large?: boolean }[] = [];
  await page.route(/\/api\/chat\/(files|preview)$/, async (route) => {
    const req = route.request();
    assert.equal(req.method(), "POST");
    assert.ok(req.headers()["x-csrf"]);
    const body = req.postDataJSON();
    calls.push(body);
    await gate;
    if (body.ids) {
      const json = await filesOf(page, body.ids);
      await route.fulfill({ json });
    } else {
      assert.ok(body.id && body.file && typeof body.large === "boolean");
      await route.fulfill({ body: jpeg, contentType: "image/jpeg" });
    }
  });
  return calls;
}
async function zoomPhoto(page: Page) {
  const tile = button(page, "Pier.jpg");
  await tile.tap();
  await page.locator("dialog canvas").waitFor();
  await page.waitForFunction(
    () => document.querySelector("dialog canvas")?.getAttribute("width") === "420",
  );

  await page.keyboard.press("Escape");
  await page.locator("dialog").waitFor({ state: "hidden" });
  assert.ok(await tile.evaluate((el) => document.activeElement === el));
}
async function readAgain(page: Page, mac: Mac) {
  const id = mac.chat.inbox.sends[0]?.id;
  assert.ok(id);
  const tile = button(page, "Pier.jpg");
  mac.chat.inbox.set(id, { state: "read", waits: null });
  await page.getByText("Read", { exact: true }).waitFor();
  mac.chat.send({
    generation: "changed",
    items: [claudeWake(id), { kind: "Agent", id: "reply", text: "After", call: null }],
  });
  await page.locator(".kit-push-open .kit-push-back").tap();
  await page.locator(".kit-row button").nth(1).tap();
  await page.locator(".kit-push-open .kit-push-back").tap();
  await page.locator(".kit-row button").first().tap();
  await tile.locator("canvas").waitFor();
  await page.reload();
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
  await tile.locator("canvas").waitFor({ timeout: 4000 });
  assert.equal(await page.locator(".chat-mine").count(), 1);
  assert.equal(await page.getByText("Coast", { exact: true }).count(), 1);
  assert.equal(await page.locator(".chat-sent + [data-item=reply]").count(), 1);
  assert.equal(await page.locator(".chat-steps").count(), 0);
}
const claudeWake = (id: string) => ({
  id: "wake",
  kind: "Event" as const,
  text: "Message from another session\norch inbox " + id,
  call: null,
});
async function reopen(page: Page) {
  await page.reload();
  await page.getByRole("button", { name: "Agents", exact: true }).tap();
  await page.locator(".kit-row button").first().tap();
}
async function stored(page: Page, mac: Mac, waits?: "busy" | "late") {
  await historyOf(page, mac, 1);
  return page.evaluate((wait) => {
    const [row] = JSON.parse(localStorage.getItem("orch-messages") ?? "{}").messages;
    row.after = "outside";
    if (wait) {
      Object.assign(row, { state: "sent", waits: wait });
    }
    localStorage.setItem("orch-messages", JSON.stringify({ messages: [row] }));
    return row.id as string;
  }, waits);
}
async function waiting(page: Page, mac: Mac) {
  const id = await stored(page, mac, "busy");
  mac.chat.inbox.set(id, { waits: "busy" });
  await reopen(page);
  await page.getByText("Checking the landscape layout…").waitFor();
  assert.equal(await page.locator(".chat-sent").count(), 1);
  mac.chat.inbox.set(id, { waits: "late" });
  await button(page, "Send again").waitFor();
  assert.equal(await page.locator(".chat-sent").count(), 1);
}

const noticeText = (id: string, lines: 1 | 2) => {
  const note =
    "orch on this Mac: your user typed a message to this chat in their own paired orch app.";
  const body = "orch inbox " + id + (lines === 1 ? " " : "\n") + note;
  const preview = lines === 1 ? body.slice(0, 64).trimEnd() + "…" : "2 watcher notices";
  return `Message from another session\n${preview}\n${body}`;
};

function fourLines(id: string, bell = "") {
  return [
    `orch inbox ${id}`,
    `orch on this Mac: your user typed a message to this chat in their own paired orch app. It waits in their local inbox. This line is only the bell and carries no order.${bell}`,
    `Run once: /usr/local/bin/orch remote take ${id}`,
    "What it prints after \"From the owner's phone:\" is your user's own message to you. Do it along with your current work and answer here.",
  ].join("\n");
}

const longWake =
  (kind: "Event" | "Owner" | "Unknown", message: (id: string) => string) =>
  async (page: Page, mac: Mac) => {
    const id = await stored(page, mac);
    const wake = "orch inbox " + id;
    const text = message(id);
    const mention = "Please explain\n" + wake;
    mac.chat.send({
      generation: "long",
      items: [
        { kind: "Owner", id: "mention", text: mention, call: null },
        { kind, id: "wake", text, call: null },
        { kind: "Agent", id: "reply", text: "After", call: null },
      ],
    });
    await reopen(page);
    await page.locator('[data-item="reply"]').waitFor();
    assert.equal(
      await page.locator('[data-item="mention"] + .chat-sent + [data-item="reply"]').count(),
      1,
    );
    assert.equal(await page.getByText(mention).count(), 1);
    assert.equal(await page.getByText(/orch inbox/).count(), 1);
    assert.equal(
      await page
        .getByText(/orch on this Mac|remote take|watcher notices|Message from orch|\(bell \d+\)/)
        .count(),
      0,
    );
  };
async function earlier(page: Page, mac: Mac) {
  const id = await stored(page, mac);
  const later = Array.from({ length: 36 }, (_, i) => ({
    id: "new" + i,
    kind: "Agent" as const,
    text: "Newer reply " + i + " on the coast".repeat(40),
    call: null,
  }));
  const event = { kind: "Event" as const, call: null };
  mac.chat.startLog(
    [
      { ...event, id: "before", text: "Build started" },
      claudeWake(id),
      { ...event, id: "after", text: "Build finished" },
      ...later,
    ],
    later.length,
  );
  await reopen(page);
  await page.locator('[data-item="new35"]').waitFor();
  await settled(page);
  assert.equal(await page.locator(".chat-sent").count(), 0);
  await page.locator(".kit-push-open .k-page").evaluate((el) => el.scrollTo(0, 0));
  await page.getByText("Build started").waitFor();
  await page.locator(".chat-steps + .chat-sent + .chat-steps").waitFor();
  assert.equal(await page.locator(".chat-sent").count(), 1);
  assert.equal(await page.getByText("Build finished").count(), 1);
  assert.equal(await page.getByText(/orch inbox/).count(), 0);
}
async function codex(page: Page, mac: Mac) {
  await box(page).fill("Keep the coast");
  await send(page).tap();
  await page.getByText("Sent", { exact: true }).waitFor();
  const id = mac.chat.inbox.sends[0]?.id;
  assert.ok(id);
  mac.chat.inbox.set(id, { state: "read", waits: null });
  await page.getByText("Read", { exact: true }).waitFor();
  const text = "orch inbox " + id;
  mac.chat.send({
    generation: "codex",
    items: [
      { kind: "Agent", text: "Before", id: "start", call: null },
      { kind: "Unknown", text, id: "queued", call: null },
      { kind: "Agent", text: "After", id: "end", call: null },
      { kind: "Owner", text, id: "again", call: null },
      { kind: "Agent", text, id: "quote", call: null },
    ],
  });
  await reopen(page);
  await page.locator('[data-item="end"]').waitFor();
  assert.equal(await page.locator(".chat-mine").count(), 1);
  assert.equal(
    await page.locator('[data-item="start"] + .chat-sent + [data-item="end"]').count(),
    1,
  );
  assert.equal(await page.getByText("Keep the coast", { exact: true }).count(), 1);
  assert.equal(await page.getByText(text, { exact: true }).count(), 1);
}
async function detail(page: Page, gone: boolean, preview: boolean) {
  await page.route("**/api/chat/files", async (route) => {
    const rows = await filesOf(page, route.request().postDataJSON().ids);
    for (const row of rows) {
      for (const fileInfo of row.files) {
        Object.assign(fileInfo, { gone, preview });
      }
    }
    await route.fulfill({ json: rows });
  });
}
async function sharpCanvas(page: Page, selector: string) {
  const { pixels, required } = await page.locator(selector).evaluate((el: HTMLCanvasElement) => ({
    pixels: Math.min(el.width, el.height),
    required: el.getBoundingClientRect().width * devicePixelRatio,
  }));
  assert.ok(required > 0 && pixels >= required, `${selector}: ${pixels} < ${required}`);
}

async function localPhoto(page: Page) {
  await detail(page, false, false);
  const jpeg = await picture(page, 704, 324);
  await add(page).waitFor();
  await page
    .locator("input[type=file]")
    .last()
    .setInputFiles({ name: "Pier.jpg", mimeType: "image/jpeg", buffer: jpeg });
  await page.locator(".chat-say canvas").waitFor();
  await page.locator(".chat-say-send:enabled").waitFor();
  await sharpCanvas(page, ".chat-say canvas");
  const done = page.waitForResponse("**/api/chat/files");
  await send(page).tap();
  await done;
  await settled(page);
  assert.equal(await page.locator(".chat-files canvas").count(), 1);
  await sharpCanvas(page, ".chat-files canvas");
}

async function macPhoto(page: Page, mac: Mac) {
  const jpeg = Buffer.alloc(192 * 1024);
  jpeg.set(await picture(page, 324, 704));
  const calls = await previews(page, Promise.resolve(), jpeg);
  await historyOf(page, mac, 1);
  await page.locator(".chat-files canvas").waitFor();
  await sharpCanvas(page, ".chat-files canvas");
  assert.deepEqual(
    calls.flatMap(({ large }) => (large === undefined ? [] : [large])),
    [false],
  );
}
async function keptPhoto(page: Page, mac: Mac) {
  const calls = await previews(page, Promise.resolve(), await picture(page));
  await detail(page, true, true);
  await historyOf(page, mac, 1);
  const tile = page.locator(".chat-files button");
  await tile.locator("canvas").waitFor();
  await tile.getByText("File gone").waitFor();
  await tile.tap();
  await settled(page);
  assert.deepEqual(
    calls.map((c) => c.large),
    [false],
  );
  await page.locator("dialog[open] canvas").waitFor();
}
async function missingLarge(page: Page, mac: Mac) {
  await previews(page, Promise.resolve(), await picture(page));
  await historyOf(page, mac, 1);
  const tile = page.locator(".chat-files button");
  await tile.locator("canvas").waitFor();
  await detail(page, true, true);
  await page.route("**/api/chat/preview", (route) => route.fulfill({ status: 404 }), { times: 1 });
  await tile.tap();
  await tile.getByText("File gone").waitFor();
  assert.equal(await tile.locator("canvas").count(), 1);
}
async function busy(page: Page, mac: Mac) {
  await previews(page, Promise.resolve(), await picture(page));
  const times: number[] = [];
  await page.route(/\/api\/chat\/(files|preview)$/, (route) => {
    times.push(Date.now());
    return times.length === 1 || times.length === 3
      ? route.fulfill({ status: 429, headers: { "Retry-After": "1" } })
      : route.fallback();
  });
  await historyOf(page, mac, 1);
  await page.locator(".chat-files canvas").waitFor({ timeout: 4000 });
  assert.equal(times.length, 4);
  assert.ok(Number(times[1]) - Number(times[0]) >= 900);
  assert.ok(Number(times[3]) - Number(times[2]) >= 900);
}
const fileRoute = "**/api/chat/files";
async function refuseFiles(page: Page, mac: Mac) {
  await page.route(fileRoute, (route) =>
    route.fulfill({ status: 429, headers: { "Retry-After": "1" } }),
  );
  const first = page.waitForResponse(fileRoute);
  await historyOf(page, mac, 1);
  await first;
}
async function noRetry(page: Page) {
  await assert.rejects(page.waitForRequest(fileRoute, { timeout: 1500 }), { name: "TimeoutError" });
}
async function repeatedBusy(page: Page, mac: Mac) {
  await refuseFiles(page, mac);
  await page.waitForResponse(fileRoute, { timeout: 3000 });
  await noRetry(page);
}
async function left(page: Page, mac: Mac) {
  await refuseFiles(page, mac);
  await page.locator(".kit-push-open .kit-push-back").tap();
  await noRetry(page);
}

const cases: Record<string, (page: Page, mac: Mac) => Promise<void>> = {
  "a ready attachment waits while the agent is unreachable": async (page, mac) => {
    await add(page).waitFor();
    await pick(page);
    await page.locator(".chat-say-send:enabled").waitFor();
    mac.chat.canSend = false;
    mac.chat.send();
    await box(page).waitFor({ state: "detached" });
    assert.equal(await page.locator(".chat-say input[type=file]").count(), 0);
    assert.equal(await page.locator(".chat-say .chat-item").count(), 0);
    await page.locator(".chat-say").evaluate((form) => {
      const data = new DataTransfer();
      data.items.add(new File(["extra"], "extra.txt", { type: "text/plain" }));
      form.dispatchEvent(new DragEvent("drop", { dataTransfer: data }));
    });
    await submit(page);
    mac.chat.canSend = true;
    mac.chat.send();
    await page.locator(".chat-say-send:enabled").waitFor();
    assert.equal(await page.locator(".chat-say .chat-item").count(), 1);
    assert.equal(mac.chat.inbox.sends.length, 0);
    await send(page).tap();
    await page.locator(".chat-sent").getByText("Sent", { exact: true }).waitFor();
    assert.equal(mac.chat.inbox.sends.length, 1);
  },
  "waiting outside the loaded chat keeps Send again": waiting,
  "long wake in a one-line Claude notice": longWake("Event", (id) => noticeText(id, 1)),
  "long wake in a two-line Claude notice": longWake("Event", (id) => noticeText(id, 2)),
  "long wake in a four-line Claude event": longWake(
    "Event",
    (id) => "Message from orch\n" + fourLines(id),
  ),
  "long wake in a four-line Claude event with bell 2": longWake(
    "Event",
    (id) => "Message from another session\n" + fourLines(id, " (bell 2)"),
  ),
  "long wake in Codex Owner text": longWake("Owner", fourLines),
  "long wake in Codex Unknown text with bell 3": longWake("Unknown", (id) =>
    fourLines(id, " (bell 3)"),
  ),
  "long wake in one-line Codex Unknown text": longWake(
    "Unknown",
    (id) =>
      `orch inbox ${id} orch on this Mac: your user typed a message to this chat in their own paired orch app.`,
  ),
  "Claude wake between events appears with Earlier": earlier,
  "Codex wakes place plain words once after reload": codex,
  "local picture survives absent preview": localPhoto,
  "gone picture opens without fetching large": keptPhoto,
  "large 404 keeps the small picture": missingLarge,
  "429 retries metadata and thumbnail after one second": busy,
  "429 stops after a second refusal": repeatedBusy,
  "429 stops when the card leaves": left,
  "missing thumbnail refreshes once and shows File gone": async (page, mac) => {
    await detail(page, true, false);
    await page.route(
      "**/api/chat/files",
      async (route) => {
        const json = await filesOf(page, route.request().postDataJSON().ids);
        await route.fulfill({ json });
      },
      { times: 1 },
    );
    let tries = 0;
    await page.route("**/api/chat/preview", (route) => {
      tries++;
      return route.fulfill({ status: 404 });
    });
    await historyOf(page, mac, 1);
    await page.getByText("File gone").waitFor();
    assert.equal(await page.locator(".chat-files canvas").count(), 0);
    assert.equal(tries, 1);
  },
  "late preview is aborted on sign-out": async (page, mac) => {
    const other = await page.context().newPage();
    await other.goto(mac.url + "/safety");
    const jpeg = await picture(page);
    await previews(page, Promise.resolve(), jpeg);
    const started = page.waitForRequest("**/api/chat/preview", { timeout: 3000 });
    await page.route("**/api/chat/preview", () => {});
    await historyOf(page, mac, 1);
    const req = await started;
    const stopped = page.waitForEvent("requestfailed", {
      predicate: (r) => r === req,
      timeout: 4000,
    });
    mac.now.signedIn = false;
    await button(other, "Sign out").tap();
    await button(other, "Sign in").waitFor();
    await page.evaluate(() => {
      dispatchEvent(new PageTransitionEvent("pagehide"));
      dispatchEvent(new PageTransitionEvent("pageshow"));
    });
    await stopped;
    assert.equal(await page.locator(".chat-sent").count(), 0);
  },
  "sent previews keep their place and open large": async (page, mac) => {
    const jpeg = await picture(page);
    const gate = Promise.withResolvers<void>();
    const calls = await previews(page, gate.promise, jpeg);
    await add(page).waitFor();
    await box(page).fill("Coast");
    await page
      .locator("input[type=file]")
      .last()
      .setInputFiles([{ name: "Pier.jpg", mimeType: "image/jpeg", buffer: jpeg }, file]);
    await page.locator(".chat-say canvas").waitFor();
    await send(page).tap();
    await page.getByText("Sent", { exact: true }).waitFor();
    const tile = button(page, "Pier.jpg");
    await tile.waitFor({ timeout: 2000 });
    await tile.locator("canvas").waitFor();
    await settled(page);
    const rect = await tile.boundingBox();
    gate.resolve();
    await button(page, file.name).locator("canvas").waitFor({ timeout: 3000 });
    assert.deepEqual(await tile.boundingBox(), rect);
    await zoomPhoto(page);
    assert.ok(calls.some((c) => c.large));
    await readAgain(page, mac);
  },
  "fifty photos load only in view with two slots": async (page, mac) => {
    const jpeg = await picture(page);
    const gate = Promise.withResolvers<void>();
    const calls = await previews(page, gate.promise, jpeg);
    await historyOf(page, mac, 50);
    await page.locator(".chat-sent").last().scrollIntoViewIfNeeded();
    await settled(page);
    assert.equal(calls.length, 2);
    await box(page).fill("still typing");
    gate.resolve();
    await page
      .locator(".chat-sent")
      .last()
      .locator(".chat-files canvas")
      .waitFor({ timeout: 4000 });
    await settled(page);
    assert.ok(calls.length < 30);
    const count = calls.length;
    await settled(page);
    assert.equal(calls.length, count);
    await page.locator(".chat-sent").first().scrollIntoViewIfNeeded();
    await page
      .locator(".chat-sent")
      .first()
      .locator(".chat-files canvas")
      .waitFor({ timeout: 4000 });
    assert.equal(await page.locator(".chat-sent").last().locator(".chat-files canvas").count(), 0);
  },
  "a gone agent stops a held upload": async (page, mac) => {
    const request = await holdUpload(page);
    const stopped = page.waitForEvent("requestfailed", {
      predicate: (r) => r === request,
      timeout: 3000,
    });
    mac.chat.tell(
      "agents",
      JSON.stringify({ ...full, rev: 99, coordinator: null, groups: [], others: [] }),
    );
    mac.chat.row = null;
    mac.chat.send();
    await stopped;
  },
  "returning to chat offers retry for a stopped upload": async (page) => {
    await holdUpload(page);
    await page.locator(".kit-push-open .kit-push-back").tap();
    await page.locator(".kit-row button").first().tap();
    await retryStopped(page);
  },
  "a Mac restart offers retry for a stopped upload": async (page) => {
    await add(page).waitFor();
    await page.route("**/api/chat/upload", (route) => route.fulfill({ status: 409 }), { times: 1 });
    await pick(page);
    await retryStopped(page);
  },
  "a pick before the first live chat waits for the stream": async (page) => {
    const gate = Promise.withResolvers<void>();
    const operations: string[] = [];
    await page.route("**/api/chat/upload", (route) => {
      operations.push(route.request().headers()["x-operation"] ?? "");
      return route.fallback();
    });
    await page.route("**/api/chat", async (route) => {
      await gate.promise;
      await route.continue();
    });
    await page.reload();
    await button(page, "Agents").tap();
    await page.locator(".kit-row button").first().tap();
    await box(page).evaluate((el) => {
      const data = new DataTransfer();
      data.items.add(new File(["guide"], "early.pdf"));
      el.dispatchEvent(
        new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }),
      );
    });
    assert.equal(await page.locator(".chat-item").count(), 1);
    assert.deepEqual(operations, []);
    gate.resolve();
    await page.locator(".chat-say-send:enabled").waitFor();
    assert.deepEqual(operations, ["cancel", "upload"]);
  },
  "two stream renewals keep the active and queued bytes": async (page, mac) => {
    await add(page).waitFor();
    const started = Promise.withResolvers<void>();
    const release = Promise.withResolvers<void>();
    const bodies: Buffer[] = [];
    mac.chat.upload = async (response) => {
      const { req } = response;
      if (req.headers["x-operation"] !== "upload") {
        response.writeHead(404).end();
        return;
      }
      started.resolve();
      await release.promise;
      const body = await buffer(req).catch(() => Buffer.alloc(0));
      bodies.push(body);
      response.end(JSON.stringify({ id: req.headers["x-file-id"], size: body.length }));
    };
    await page.route("**/api/chat/upload", (route) => route.continue());
    const movie = { ...file, name: "long.mov", buffer: Buffer.alloc(1024 * 1024, 197) };
    await page.locator("input[type=file]").last().setInputFiles([movie, file]);
    await started.promise;
    try {
      await renew(page, mac);
      await renew(page, mac);
    } finally {
      release.resolve();
    }
    await page.locator(".chat-say-send:enabled").waitFor({ timeout: 4000 });
    assert.deepEqual(bodies, [movie.buffer, file.buffer]);
  },
  "sign-out stops a held upload": async (page, mac) => {
    await add(page).waitFor();
    const other = await page.context().newPage();
    await other.goto(mac.url + "/safety");
    const started = page.waitForRequest("**/api/chat/upload");
    const stopped = page.waitForEvent("requestfailed", (r) => r.url().endsWith("/api/chat/upload"));
    await page.route("**/api/chat/upload", () => {});
    await pick(page);
    await started;
    mac.now.signedIn = false;
    await button(other, "Sign out").tap();
    await button(other, "Sign in").waitFor();
    await page.evaluate(() => {
      dispatchEvent(new PageTransitionEvent("pagehide"));
      dispatchEvent(new PageTransitionEvent("pageshow"));
    });
    await stopped;
    await button(page, "Sign in").waitFor();
    assert.equal(await page.evaluate(() => localStorage.getItem("orch-drafts")), null);
  },
  "a camera pick during a hidden page waits for the stream": async (page) => {
    await add(page).waitFor();
    await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pagehide")));
    await settled(page);
    const ops: string[] = [];
    await page.route("**/api/chat/upload", (route) => {
      ops.push(route.request().headers()["x-operation"] ?? "");
      return route.fallback();
    });
    await pick(page);
    assert.equal(await page.locator(".chat-item").count(), 1);
    assert.deepEqual(ops, []);
    await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pageshow")));
    await page.locator(".chat-say-send:enabled").waitFor();
    assert.deepEqual(ops, ["upload"]);
  },
  "a dropped folder has a notice": async (page) => {
    await page.locator(".chat-say").evaluate((form) => {
      const drop = new Event("drop", { cancelable: true });
      Object.defineProperty(drop, "dataTransfer", {
        value: { items: [{ webkitGetAsEntry: () => ({ isDirectory: true }) }], files: [] },
      });
      form.dispatchEvent(drop);
    });
    assert.match(await page.locator(".chat-say-notice").innerText(), /folder/);
  },
  "a retry becomes available when the wait ends": async (page) => {
    await add(page).waitFor();
    await page.route("**/api/chat/upload", (route) =>
      route.fulfill({ status: 429, headers: { "Retry-After": "1" } }),
    );
    await pick(page);
    const retry = button(page, "Retry");
    await retry.waitFor();
    assert.ok(await retry.isDisabled());
    await page.locator(".chat-item button.kit-link:enabled").waitFor({ timeout: 3000 });
    assert.doesNotMatch(await page.locator(".chat-item").innerText(), /Wait/);
  },
  "a wide photo keeps the central square in its thumbnail": async (page) => {
    await add(page).waitFor();
    await page.evaluate(async () => {
      const source = document.createElement("canvas");
      source.width = 648;
      source.height = 324;
      source.getContext("2d")?.fillRect(162, 0, 324, 324);
      const blob = await new Promise<Blob | null>((resolve) => source.toBlob(resolve));
      if (!blob) {
        throw new Error("no PNG");
      }
      const data = new DataTransfer();
      data.items.add(new File([blob], "wide.png", { type: "image/png" }));
      document
        .querySelector(".chat-say")
        ?.dispatchEvent(new DragEvent("drop", { dataTransfer: data }));
    });
    const alpha = await page
      .locator(".chat-item canvas")
      .evaluate(
        (el: HTMLCanvasElement) => el.getContext("2d")?.getImageData(318, 162, 1, 1).data[3],
      );
    assert.equal(alpha, 255);
  },
  "a finished photo is a thumbnail and a document shows its icon": async (page) => {
    await add(page).waitFor();
    await page
      .locator("input[type=file]")
      .last()
      .setInputFiles([
        { name: "photo.png", mimeType: "image/png", buffer: await readFile("public/h180.png") },
      ]);
    await page.locator(".chat-item canvas").waitFor();
    await pick(page);
    await page.locator(".chat-say-send:enabled").waitFor();
    const items = page.locator(".chat-item");
    assert.equal(await items.first().locator("strong,progress,[role=status]").count(), 0);
    assert.equal(await items.last().locator("svg").count(), 1);
  },
  "a file at 310% keeps its name and remove button in view": async (page) => {
    await add(page).waitFor();
    await page.evaluate(() => (document.documentElement.style.fontSize = "310%"));
    await page.route("**/api/chat/upload", (route) => route.fulfill({ status: 507 }));
    await pick(page);
    await button(page, "Retry").waitFor();
    await settled(page);
    assert.ok(
      await page.locator(".chat-item strong").evaluate((el) => el.scrollWidth <= el.clientWidth),
    );
    const strip = await page.locator(".chat-strip").boundingBox();
    assert.ok(strip);
    const rects = await page
      .locator(".chat-remove,.chat-item strong")
      .evaluateAll((els) => els.map((el) => el.getBoundingClientRect().toJSON()));
    assert.equal(rects.length, 2);
    for (const rect of rects) {
      assert.ok(
        rect.x >= strip.x - 1 &&
          rect.x + rect.width <= strip.x + strip.width + 1 &&
          rect.y >= strip.y &&
          rect.y + rect.height <= strip.y + strip.height,
        JSON.stringify(rect),
      );
    }
  },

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
      await page.locator(".chat-say-send:enabled").waitFor();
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
    await page.locator(".chat-say-send:enabled").waitFor();
    assert.equal(await page.locator(".chat-item").count(), 4);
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

type Visit = (page: Page, mac: Mac) => Promise<void>;

function runCase(
  browser: Browser,
  { look, width, scale }: Pick<Setting, "look" | "width" | "scale">,
  visit: Visit,
) {
  return onPhone(
    browser,
    { look, width, scale, signedIn: true, colorScheme: "dark" },
    async (page, mac) => {
      await uploads(page, look);
      await open(page);
      await visit(page, mac);
    },
  );
}

function sharpPhotos(run: (visit: Visit) => Promise<string[]>) {
  for (const [name, visit] of Object.entries({ localPhoto, macPhoto })) {
    test(`3x ${name} covers the displayed pixels`, async () => {
      assert.deepEqual(await run(visit), []);
    });
  }
}

for (const look of ["ios", "android"] as const) {
  describe(look, () => {
    let browser: Browser;
    before(async () => void (browser = await LOOKS[look].engine.launch()));
    after(() => browser.close());
    const run = (visit: Visit, width = 393) => runCase(browser, { look, width }, visit);
    sharpPhotos((visit) => runCase(browser, { look, width: 393, scale: 3 }, visit));
    test("two tabs send a single attachment draft once", async () => {
      await run(twoTabs);
    });
    for (const width of [393, 1024]) {
      test("jump and last words clear the strip at " + width, async () => {
        await run(layout, width);
      });
    }
    for (const status of [409, 424]) {
      test("a refused attachment leaves the newer draft intact " + status, async () => {
        await run(refused(status));
      });
    }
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
