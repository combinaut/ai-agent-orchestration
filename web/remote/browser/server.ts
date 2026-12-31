import { full } from "#test/todo/sample.ts";
import { readFile } from "node:fs/promises";
import { createServer, type ServerResponse } from "node:http";

const root = new URL("../../../", import.meta.url);
const read = (path: string) => readFile(new URL(path, root), "utf8");
const FILES: Record<string, [string, string]> = {
  "/app/": ["index.html", "text/html; charset=utf-8"],
  "/app/app.js": ["app.js", "text/javascript"],
  "/app/app.css": ["app.css", "text/css; charset=utf-8"],
};

/** The header that the Rust server sends, read from its source. */
async function policy(): Promise<string> {
  const found = /const CSP: &str = "([^"]+)"/.exec(await read("src/external/remote/http.rs"))?.[1];

  if (!found) {
    throw new Error("no CSP in http.rs");
  }

  return found;
}

function stream(response: ServerResponse) {
  const list = { ...full, captured_utc: Math.floor(Date.now() / 1000) };
  response.writeHead(200, { "content-type": "text/event-stream" });
  response.write(`event: todo\ndata: ${JSON.stringify(list)}\n\n`);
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

/** Serves the committed build with sample data on 127.0.0.1. */
export async function serve(signedIn: boolean) {
  const csp = await policy();
  const session = { signed_in: signedIn, csrf: "t", seconds_left: 300 };

  const server = createServer((request, response) => {
    response.setHeader("content-security-policy", csp);

    if (request.url === "/api/stream") {
      stream(response);
    } else if (request.url === "/api/session") {
      response.end(JSON.stringify(session));
    } else if (request.url === "/api/activity") {
      response.end("300");
    } else {
      void file(response, request.url ?? "");
    }
  });

  const { promise, resolve } = Promise.withResolvers<void>();
  server.listen(0, "127.0.0.1", resolve);
  await promise;
  const address = server.address();

  if (!address || typeof address === "string") {
    throw new Error("no port");
  }

  return {
    url: `http://127.0.0.1:${address.port}/app/`,
    close() {
      server.closeAllConnections();
      server.close();
    },
  };
}
