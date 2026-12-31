import KitSheet from "#app/kit/KitSheet.vue";
import { enableAutoUnmount, mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test } from "vitest";

enableAutoUnmount(afterEach);

function sheet() {
  return mount(KitSheet, {
    attachTo: document.body,
    props: { opened: false, title: "Merge" },
    slots: { page: "<button id='opener'>Open</button>", default: "Detail" },
  });
}

test("focus goes into the sheet and back to the row", async () => {
  const view = sheet();
  const opener = view.find<HTMLElement>("#opener").element;
  opener.focus();

  await view.setProps({ opened: true });
  await view.vm.$nextTick();
  assert.equal(document.activeElement, view.find("h2").element);
  assert.equal(document.documentElement.classList.contains("kit-sheet-open"), true);
  assert.notEqual(opener.closest("[inert]"), null);

  await view.setProps({ opened: false });
  await view.vm.$nextTick();
  assert.equal(document.activeElement, opener);
  assert.equal(document.documentElement.classList.contains("kit-sheet-open"), false);
  assert.notEqual(view.find("[role=dialog]").attributes("inert"), undefined);
});

test("the dialog is named by its title", () => {
  const view = sheet();
  const id = view.find("[role=dialog]").attributes("aria-labelledby");

  assert.ok(id);
  assert.equal(view.find("h2").attributes("id"), id);
});

test("Escape, the Close button and a long drag down close the sheet", async () => {
  const view = sheet();
  await view.setProps({ opened: true });
  const grab = view.find<HTMLElement>(".kit-grab");
  grab.element.setPointerCapture = () => {};

  await view.find("[role=dialog]").trigger("keydown", { key: "Escape" });
  await view.find("[role=dialog] button").trigger("click");
  await grab.trigger("pointerdown", { clientY: 100 });
  await grab.trigger("pointerup", { clientY: 150 });
  assert.equal(view.emitted("close")?.length, 2);

  await grab.trigger("pointerdown", { clientY: 100 });
  await grab.trigger("pointerup", { clientY: 200 });
  assert.equal(view.emitted("close")?.length, 3);
});
