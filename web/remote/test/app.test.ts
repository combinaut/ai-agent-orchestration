import App from "#app/App.vue";
import { mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { test } from "vitest";

test("the app opens", () => {
  assert.match(mount(App).text(), /orch/);
});
