import { serve } from "#browser/server.ts";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

for (const [name, type] of [
  ["app.webmanifest", "application/manifest+json"],
  ["h180.png", "image/png"],
  ["h192.png", "image/png"],
  ["h512.png", "image/png"],
] as const) {
  test(`the signed-out fixture serves and revalidates ${name}`, async (t) => {
    const server = await serve(false);
    t.after(() => server.close());
    const url = `${server.url}/${name}`;
    const first = await fetch(url);
    assert.equal(first.status, 200);
    assert.equal(first.headers.get("content-type"), type);
    assert.equal(first.headers.get("cache-control"), "no-cache");
    const bytes = Buffer.from(await first.arrayBuffer());
    assert.deepEqual(bytes, await readFile(new URL(`../public/${name}`, import.meta.url)));
    const tag = `"${createHash("sha256").update(bytes).digest("hex")}"`;
    assert.equal(first.headers.get("etag"), tag);
    const known = await fetch(url, { headers: { "if-none-match": tag } });
    assert.equal(known.status, 304);
    assert.equal(known.headers.get("etag"), tag);
    assert.equal((await known.arrayBuffer()).byteLength, 0);
  });
}
