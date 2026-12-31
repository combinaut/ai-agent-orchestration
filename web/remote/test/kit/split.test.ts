import KitSplit from "#app/kit/KitSplit.vue";
import { mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

afterEach(() => vi.unstubAllGlobals());

class FakeQuery extends EventTarget {
  matches = false;

  set(matches: boolean) {
    this.matches = matches;
    this.dispatchEvent(new Event("change"));
  }
}

test("the detail stands beside the list only on a wide page", async () => {
  const query = new FakeQuery();
  vi.stubGlobal("matchMedia", () => query);
  const props = { label: "To do", detailLabel: "Selected item" };
  const split = mount(KitSplit, { props, slots: { list: "List", detail: "Detail" } });
  assert.equal(split.text(), "List");

  query.set(true);
  await split.vm.$nextTick();
  assert.equal(split.find("section").attributes("aria-label"), "Selected item");
  assert.equal(split.text(), "ListDetail");
});
