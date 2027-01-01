import KitTabs from "#app/kit/KitTabs.vue";
import { mountInApp } from "#test/inApp.ts";
import { enableAutoUnmount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";
import { h } from "vue";

enableAutoUnmount(afterEach);
afterEach(() => vi.restoreAllMocks());

const TABS = [
  { name: "todo", label: "To do", icon: "todo" },
  { name: "agents", label: "Agents", icon: "agents" },
  { name: "prs", label: "PRs", icon: "prs" },
  { name: "more", label: "More", icon: "more" },
] as const;
const SLOT_PX = 80;

/** A bar of four tabs, 80 px each, that starts at the left edge. */
function openTabs() {
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(SLOT_PX);
  const picked: string[] = [];
  const onPick = (name: string) => picked.push(name);
  const app = mountInApp(() => h(KitTabs, { tabs: TABS, active: "todo", onPick }));
  const bar = app.find(".kit-tabs-in");
  Object.assign(bar.element, { setPointerCapture: () => {} });
  const point = (name: string, clientX: number) =>
    bar.trigger(name, { pointerId: 1, isPrimary: true, clientX, clientY: 0 });
  const isOn = () => app.findAll("nav button").map((tab) => tab.classes("kit-tab-on"));

  return { app, picked, point, isOn };
}

test("a finger that slides along the bar opens the tab where it lets go", async () => {
  const { app, picked, point, isOn } = openTabs();
  await point("pointerdown", 40);
  await point("pointermove", 45);
  assert.deepEqual(isOn(), [true, false, false, false]);

  await point("pointermove", 200);
  assert.deepEqual(isOn(), [false, false, true, false]);
  assert.deepEqual(picked, []);

  await point("pointerup", 200);
  assert.deepEqual(picked, ["prs"]);

  await app.findAll("nav button")[0]?.trigger("click", { detail: 1 });
  assert.deepEqual(picked, ["prs"]);
});

test("a slide that the browser ends opens nothing, and the next tap counts", async () => {
  const { app, picked, point, isOn } = openTabs();
  await point("pointerdown", 40);
  await point("pointermove", 280);
  await point("pointercancel", 280);
  assert.deepEqual(isOn(), [true, false, false, false]);
  assert.deepEqual(picked, []);

  await point("pointerdown", 120);
  await point("pointerup", 120);
  await app.findAll("nav button")[1]?.trigger("click", { detail: 1 });
  assert.deepEqual(picked, ["agents"]);
});

test("a second finger leaves the first slide in control of the pill", async () => {
  const { app, picked, point } = openTabs();
  const pill = app.get<HTMLElement>(".kit-pill").element;
  await point("pointerdown", 40);
  await point("pointermove", 70);
  assert.equal(pill.style.transform, "translateX(30px)");
  await app.get(".kit-tabs-in").trigger("pointerdown", { pointerId: 2, isPrimary: false });
  await point("pointerup", 70);
  assert.equal(pill.style.transform, "translateX(0%)");
  assert.deepEqual(picked, []);
});
