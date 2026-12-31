import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "vitest";

const read = (path: string) => readFileSync(`src/${path}`, "utf8");

test("app.css reads the classes of every Konsta part in use, and of no other", () => {
  const parts = readdirSync("src", { recursive: true, encoding: "utf8" })
    .filter((path) => path.endsWith(".vue"))
    .flatMap(
      (path) => /import \{([^}]*)\} from "konsta\/vue"/.exec(read(path))?.[1]?.split(",") ?? [],
    )
    .map((name) => name.trim().slice(1))
    .filter(Boolean);
  const wanted = [...new Set(parts)].toSorted();
  const named = [...read("app.css").matchAll(/\{(App,[^}]*)\}/g)].map((found) =>
    found[1]?.split(","),
  );

  assert.deepEqual(named, [wanted, wanted]);
});
