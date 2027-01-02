import { empty as emptyAgents, full as fullAgents } from "#test/agents/sample.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import { ChatSide } from "#browser/chatSide.ts";
import { empty as emptyMachine, full as fullMachine } from "#test/machine/sample.ts";
import { empty as emptyPrs, full as fullPrs } from "#test/prs/sample.ts";
import { full as fullSafety } from "#test/safety/sample.ts";
import { empty as emptyTodo, full as fullTodo } from "#test/todo/sample.ts";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { createServer, type ServerResponse } from "node:http";
import { setTimeout } from "node:timers/promises";

export type DataMode = "full" | "failed" | "long" | "calm" | "weak";

export const LONG_TITLE = "Keep every word of this title ".repeat(6).slice(0, 160);
export const LONG_TEXT = `${"Every word of this long text can be read. ".repeat(20)}Should it ship today?`;
const long = (letters: number) => "w".repeat(letters);
export const LONG_OWNER = long(48);

const root = new URL("../../../", import.meta.url);
const read = (path: string) => readFile(new URL(path, root), "utf8");
const PAGES = new Set(["/", "/todo", "/agents", "/prs", "/machine", "/safety", "/pair"]);
const FILES = {
  "index.html": "text/html; charset=utf-8",
  "app.js": "text/javascript; charset=utf-8",
  "app.css": "text/css; charset=utf-8",
  "app.webmanifest": "application/manifest+json",
  "h180.png": "image/png",
  "h192.png": "image/png",
  "h512.png": "image/png",
  "licenses.txt": "text/plain; charset=utf-8",
};

type Files = Map<string, { bytes: Buffer; tag: string | null; type: string }>;

async function loadFiles(): Promise<Files> {
  const files = Object.entries(FILES).map(async ([name, type]) => {
    const bytes = await readFile(new URL(`web/remote/dist/${name}`, root));
    const tag =
      name === "index.html" ? null : `"${createHash("sha256").update(bytes).digest("hex")}"`;
    const path = tag ? `/${name}` : "/";
    return [path, { bytes, tag, type }] as const;
  });
  return new Map(await Promise.all(files));
}

/** The header that the Rust server sends, read from its source. */
async function policy(): Promise<string> {
  const found = /const CSP: &str = "([^"]+)"/.exec(await read("src/external/remote/http.rs"))?.[1];

  if (!found) {
    throw new Error("no CSP in http.rs");
  }

  return found;
}

function failedSnapshots(now: number) {
  const status = { kind: "Unavailable", data: { since_utc: now - 300 } } as const;

  return {
    todo: { ...fullTodo, captured_utc: now },
    agents: { ...emptyAgents, captured_utc: now, status },
    prs: { ...emptyPrs, captured_utc: now, status },
    machine: { ...emptyMachine, captured_utc: now, status },
  };
}

/** The longest texts that the Mac may send, more than 99 open items and a part that failed. */
function longSnapshots(now: number) {
  const failures: [string, number][] = [["Host readings", now]];
  const pulls = fullPrs.items.map((item) => ({
    ...item,
    title: LONG_TITLE,
    repo: `example/${long(60)}`,
    owner: long(48),
  }));
  const [loneWorker, ...others] = fullAgents.others;
  const worker = fullAgents.groups[0]?.workers[0];
  const named = { ...worker, id: loneWorker?.id, owner_name: LONG_OWNER, task: long(96) };

  return {
    todo: {
      ...fullTodo,
      captured_utc: now,
      omitted: 99,
      questions: fullTodo.questions.map((item) => ({
        ...item,
        title: LONG_TITLE,
        text: LONG_TEXT,
      })),
    },
    agents: { ...fullAgents, captured_utc: now, others: [named, ...others] },
    prs: { ...fullPrs, captured_utc: now, items: pulls },
    machine: { ...fullMachine, captured_utc: now, failures, active_slots: [long(48)] },
  };
}

/** As many of 64 long texts as the Mac sends. */
async function manyTexts(now: number) {
  const budget = Number(
    /MAX_TEXT_BYTES: usize = ([\d_]+);/
      .exec(await read("src/domain/remote/todo.rs"))?.[1]
      ?.replaceAll("_", ""),
  );
  const [question] = fullTodo.questions;

  if (!question || !budget) {
    throw new Error("no question or no MAX_TEXT_BYTES in todo.rs");
  }

  const text = "Long words. ".repeat(200).slice(0, 2_000);
  const fitting = Math.floor(budget / JSON.stringify(text).length);
  const questions = Array.from({ length: 64 }, (_, index) => ({
    ...question,
    id: `w-${index}`,
    title: `${text.slice(0, 159)}…`,
    reminder_due: false,
    ...(index < fitting ? { text } : { text_on_mac: true }),
  }));

  return { ...snapshots(now, "full"), todo: { ...emptyTodo, captured_utc: now, questions } };
}

function snapshots(now: number, mode: DataMode, agents: AgentsSnapshot = fullAgents) {
  if (mode === "failed") {
    return failedSnapshots(now);
  }

  if (mode === "long") {
    return longSnapshots(now);
  }

  const usage = fullMachine.usage.map((row, index) =>
    index === 0 ? { ...row, reset_utc: now + 3_600, avoided_until_utc: now + 2 * 86_400 } : row,
  );

  return {
    todo: { ...(mode === "calm" ? emptyTodo : fullTodo), captured_utc: now },
    agents: { ...agents, captured_utc: now },
    prs: { ...fullPrs, captured_utc: now },
    machine: { ...fullMachine, captured_utc: now, usage },
  };
}

/** A phone line that brings 1,400 bytes each 100 ms. */
async function trickle(response: ServerResponse, bytes: Buffer) {
  for (let sent = 0; sent < bytes.length && !response.destroyed; sent += 1_400) {
    response.write(bytes.subarray(sent, sent + 1_400));
    // oxlint-disable-next-line no-await-in-loop
    await setTimeout(100);
  }
}

export type Mac = Awaited<ReturnType<typeof serve>>;

async function stream(response: ServerResponse, { mode, nextUtc, now }: Options) {
  const utc = nextUtc();
  const events = mode === "weak" ? await manyTexts(utc) : snapshots(utc, mode, now.agents);
  response.writeHead(200, { "content-type": "text/event-stream" });

  const frames = Object.entries(events)
    .map(([name, data]) => `event: ${name}\ndata: ${JSON.stringify(data)}\n\n`)
    .join("");

  if (mode === "weak") {
    await trickle(response, Buffer.from(frames));
  } else {
    response.write(frames);
  }
}

function safety(response: ServerResponse, mode: DataMode) {
  if (mode === "failed") {
    response.writeHead(503).end();
    return;
  }

  const now = Math.floor(Date.now() / 1000);
  const body = { ...fullSafety, captured_utc: now };
  response.writeHead(200, { "content-type": "application/json" });
  response.end(JSON.stringify(body));
}

function file(response: ServerResponse, path: string, files: Files) {
  const asset = files.get(PAGES.has(path) ? "/" : path);

  if (!asset) {
    response.writeHead(404).end();
    return;
  }

  response.setHeader("content-type", asset.type);
  if (asset.tag) {
    response.setHeader("cache-control", "no-cache");
    response.setHeader("etag", asset.tag);
    if (response.req.headers["if-none-match"] === asset.tag) {
      response.writeHead(304).end();
      return;
    }
  }

  response.end(asset.bytes);
}

/** What a test changes while the Mac runs. */
interface Now {
  signedIn: boolean;
  agents?: AgentsSnapshot;
}

interface Options {
  now: Now;
  mode: DataMode;
  files: Files;
  nextUtc: () => number;
  chat: ChatSide;
}

const sessionOf = ({ signedIn }: Now) =>
  JSON.stringify({
    signed_in: signedIn,
    csrf: "t",
    seconds_left: 300,
    device: signedIn ? "phone" : null,
  });

function route(url: string, response: ServerResponse, options: Options) {
  if (url === "/api/stream") {
    void stream(response, options).then(() => options.chat.open(response));
  } else if (url.startsWith("/api/chat")) {
    void options.chat.answer(response);
  } else if (url === "/api/session") {
    response.end(sessionOf(options.now));
  } else if (url === "/api/safety") {
    safety(response, options.mode);
  } else if (url === "/api/activity") {
    response.end("300");
  } else if (url === "/signout") {
    response.end("null");
  } else {
    file(response, url, options.files);
  }
}

/** Each call gives a time at least one minute after the last one. */
function minutesFromNow() {
  let minutes = 0;

  return () => {
    const utc = Math.floor(Date.now() / 1000) + 60 * minutes;
    minutes += 1;

    return utc;
  };
}

/** Serves the committed build with sample data on 127.0.0.1. */
export async function serve(signedIn: boolean, mode: DataMode = "full") {
  const [csp, files] = await Promise.all([policy(), loadFiles()]);
  const now: Now = { signedIn };
  const nextUtc = minutesFromNow();
  const chat = new ChatSide();
  const server = createServer((request, response) => {
    response.setHeader("content-security-policy", csp);
    response.setHeader("cache-control", "no-store");
    route(request.url ?? "", response, { now, mode, files, nextUtc, chat });
  });

  server.maxConnections = 16;
  const { promise, resolve } = Promise.withResolvers<void>();
  server.listen(0, "127.0.0.1", resolve);
  await promise;
  const address = server.address();

  if (!address || typeof address === "string") {
    throw new Error("no port");
  }

  return {
    url: `http://127.0.0.1:${address.port}`,
    chat,
    now,
    close() {
      server.closeAllConnections();
      server.close();
    },
  };
}
