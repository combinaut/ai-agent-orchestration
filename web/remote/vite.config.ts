import tailwindcss from "@tailwindcss/vite";
import vue from "@vitejs/plugin-vue";
import { appendFileSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";
import { strictTemplates } from "./build/strictTemplates.ts";

const path = (relative: string) => fileURLToPath(new URL(relative, import.meta.url));

export default defineConfig({
  root: path("src"),
  publicDir: path("public"),
  plugins: [
    // Hoisted static markup is written through innerHTML.
    vue({
      template: { compilerOptions: { hoistStatic: false, nodeTransforms: [strictTemplates] } },
    }),
    tailwindcss(),
    {
      name: "tailwind-license",
      apply: "build",
      writeBundle() {
        const license = readFileSync(path("node_modules/tailwindcss/LICENSE"), "utf8");
        appendFileSync(path("dist/licenses.txt"), `\n## tailwindcss (MIT)\n\n${license}`);
      },
    },
  ],
  build: {
    outDir: path("dist"),
    emptyOutDir: true,
    license: { fileName: "licenses.txt" },
    modulePreload: { polyfill: false },
    reportCompressedSize: false,
    rolldownOptions: {
      output: {
        entryFileNames: "app.js",
        codeSplitting: false,
        assetFileNames: (asset) =>
          asset.names[0]?.endsWith(".css") ? "app.css" : "[name][extname]",
      },
    },
  },
  test: {
    root: path("."),
    environment: "happy-dom",
    setupFiles: ["test/setup.ts"],
    server: { deps: { inline: ["konsta"] } },
    include: ["test/**/*.test.ts"],
    coverage: {
      enabled: true,
      provider: "v8",
      include: ["src/**/*.{ts,vue}"],
      exclude: ["src/types/**"],
      reporter: ["text-summary"],
      thresholds: { lines: 80, branches: 80 },
    },
  },
});
