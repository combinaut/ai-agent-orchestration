import { empty as emptyAgents, full as fullAgents } from "#test/agents/sample.ts";
import { empty as emptyMachine, full as fullMachine } from "#test/machine/sample.ts";
import { empty as emptyPrs, full as fullPrs } from "#test/prs/sample.ts";
import { full as fullSafety } from "#test/safety/sample.ts";
import { full as fullTodo } from "#test/todo/sample.ts";
import { readFile } from "node:fs/promises";
import { createServer, type ServerResponse } from "node:http";

export type DataMode = "full" | "failed";

const root = new URL("../../../", import.meta.url);
const read = (path: string) => readFile(new URL(path, root), "utf8");
const PAGES = ["/", "/todo", "/agents", "/prs", "/machine", "/safety", "/pair"];
const FILES: Record<string, [string, string]> = {
  "/app.js": ["app.js", "text/javascript"],
  "/app.css": ["app.css", "text/css; charset=utf-8"],
  ...Object.fromEntries(PAGES.map((path) => [path, ["index.html", "text/html; charset=utf-8"]])),
};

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

function snapshots(now: number, mode: DataMode) {
  if (mode === "failed") {
    return failedSnapshots(now);
  }

  const usage = fullMachine.usage.map((row, index) =>
    index === 0 ? { ...row, reset_utc: now + 3_600, avoided_until_utc: now + 2 * 86_400 } : row,
  );

  return {
    todo: { ...fullTodo, captured_utc: now },
    agents: { ...fullAgents, captured_utc: now },
    prs: { ...fullPrs, captured_utc: now },
    machine: { ...fullMachine, captured_utc: now, usage },
  };
}

function stream(response: ServerResponse, mode: DataMode) {
  const now = Math.floor(Date.now() / 1000);
  const events = snapshots(now, mode);
  response.writeHead(200, { "content-type": "text/event-stream" });

  for (const [name, data] of Object.entries(events)) {
    response.write(`event: ${name}\ndata: ${JSON.stringify(data)}\n\n`);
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

async function file(response: ServerResponse, path: string) {
  const [name, type] = FILES[path] ?? [];

  if (!name) {
    response.writeHead(404).end();
    return;
  }

  response.writeHead(200, { "content-type": type });
  response.end(await read(`web/remote/dist/${name}`));
}

function route(
  url: string,
  response: ServerResponse,
  options: { session: string; mode: DataMode },
) {
  if (url === "/api/stream") {
    stream(response, options.mode);
  } else if (url === "/api/session") {
    response.end(options.session);
  } else if (url === "/api/safety") {
    safety(response, options.mode);
  } else if (url === "/api/activity") {
    response.end("300");
  } else {
    void file(response, url);
  }
}

/** Serves the committed build with sample data on 127.0.0.1. */
export async function serve(signedIn: boolean, mode: DataMode = "full") {
  const csp = await policy();
  const session = JSON.stringify({ signed_in: signedIn, csrf: "t", seconds_left: 300 });
  const server = createServer((request, response) => {
    response.setHeader("content-security-policy", csp);
    route(request.url ?? "", response, { session, mode });
  });

  const { promise, resolve } = Promise.withResolvers<void>();
  server.listen(0, "127.0.0.1", resolve);
  await promise;
  const address = server.address();

  if (!address || typeof address === "string") {
    throw new Error("no port");
  }

  return {
    url: `http://127.0.0.1:${address.port}`,
    close() {
      server.closeAllConnections();
      server.close();
    },
  };
}
