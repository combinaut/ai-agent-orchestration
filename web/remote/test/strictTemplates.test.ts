import { strictTemplates } from "#build/strictTemplates.ts";
import { compile } from "@vue/compiler-dom";
import assert from "node:assert/strict";
import { test } from "vitest";

const build = (template: string) => compile(template, { nodeTransforms: [strictTemplates] });

test.each([
  '<p style="color: red">x</p>',
  '<div><p v-if="a" style="color: red" /></div>',
  '<p v-html="name" />',
  '<p :innerHTML="name" />',
  '<iframe :srcdoc="name" />',
])("refuses %s", (template) => {
  assert.throws(() => build(template), SyntaxError);
});

test("accepts a bound style and text", () => {
  assert.match(build('<p :style="{ width }">{{ name }}</p>').code, /width/);
});
