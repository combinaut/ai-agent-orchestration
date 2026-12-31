import KitPush from "#app/kit/KitPush.vue";
import { enableAutoUnmount, flushPromises, mount } from "@vue/test-utils";
import { kApp } from "konsta/vue";
import assert from "node:assert/strict";
import { afterEach, test } from "vitest";
import { defineComponent, h } from "vue";

enableAutoUnmount(afterEach);

/** A finger that holds still has no speed. */
const holdStill = () => new Promise((resolve) => setTimeout(resolve, 120));

function host(opened = false) {
  const Wrapper = defineComponent({
    props: { opened: Boolean, row: { type: Boolean, default: true } },
    emits: ["close"],
    setup(props, { emit }) {
      return () =>
        h(kApp, { theme: "ios" }, () => [
          h("main", { tabindex: -1 }, [
            props.row && h("button", { id: "opener" }, "Open"),
            h(
              KitPush,
              {
                opened: props.opened,
                backLabel: "Agents",
                title: "tide",
                subtitle: "Worker of Harbor",
                band: 3,
                onClose: () => emit("close"),
              },
              { default: () => "Detail" },
            ),
          ]),
        ]);
    },
  });

  return mount(Wrapper, { attachTo: document.body, props: { opened } });
}

test("focus moves into the pushed page heading and back to the row button", async () => {
  const view = host(false);
  const opener = view.find<HTMLElement>("#opener").element;
  opener.focus();

  await view.setProps({ opened: true });
  await view.vm.$nextTick();
  assert.ok(document.activeElement === view.find("h2").element);
  assert.equal(view.find(".kit-push").attributes("inert"), undefined);
  assert.equal(view.find(".kit-push-back.kit-glass").exists(), true);

  await view.setProps({ opened: false });
  await view.vm.$nextTick();
  assert.ok(document.activeElement === opener);
  assert.notEqual(view.find(".kit-push").attributes("inert"), undefined);
});

test("back button, Escape, and a swipe from anywhere close the pushed page", async () => {
  const view = host(true);
  const push = view.find(".kit-push");

  await push.find("button.kit-push-back").trigger("click");
  await push.trigger("keydown", { key: "Escape" });
  assert.equal(view.emitted("close")?.length, 2);

  await push.trigger("pointerdown", { isPrimary: true, clientX: 150, clientY: 100 });
  await push.trigger("pointermove", { isPrimary: true, clientX: 280, clientY: 100 });
  await push.trigger("pointerup", { isPrimary: true, clientX: 280, clientY: 100 });
  assert.equal(view.emitted("close")?.length, 3);

  await push.trigger("pointerdown", { isPrimary: true, clientX: 12, clientY: 100 });
  await push.trigger("pointermove", { isPrimary: true, clientX: 50, clientY: 100 });
  await holdStill();
  await push.trigger("pointerup", { isPrimary: true, clientX: 50, clientY: 100 });
  assert.equal(view.emitted("close")?.length, 3);

  await push.trigger("pointerdown", { isPrimary: true, clientX: 12, clientY: 100 });
  await push.trigger("pointermove", { isPrimary: true, clientX: 12, clientY: 140 });
  await push.trigger("pointermove", { isPrimary: true, clientX: 120, clientY: 140 });
  await push.trigger("pointerup", { isPrimary: true, clientX: 120, clientY: 140 });
  assert.equal(view.emitted("close")?.length, 3);

  await push.trigger("pointerdown", { isPrimary: true, clientX: 12, clientY: 100 });
  await push.trigger("pointermove", { isPrimary: true, clientX: 120, clientY: 105 });
  await push.trigger("pointerup", { isPrimary: true, clientX: 120, clientY: 105 });
  assert.equal(view.emitted("close")?.length, 4);
});

test("focus goes to the list when the row is gone", async () => {
  const view = host(false);
  view.find<HTMLElement>("#opener").element.focus();
  await view.setProps({ opened: true });
  await view.vm.$nextTick();

  await view.setProps({ opened: false, row: false });
  await view.vm.$nextTick();
  assert.ok(document.activeElement === view.find("main").element);
});

test("a swipe that the browser takes over leaves the page open and in place", async () => {
  const view = host(true);
  const push = view.find<HTMLElement>(".kit-push");

  await push.trigger("pointerdown", { isPrimary: true, clientX: 12, clientY: 100 });
  await push.trigger("pointermove", { isPrimary: true, clientX: 200, clientY: 100 });
  assert.match(push.attributes("style") ?? "", /translateX\(188px\)/);
  await push.trigger("pointercancel", { isPrimary: true, clientX: 200, clientY: 100 });
  assert.equal(view.emitted("close"), undefined);
  assert.doesNotMatch(push.attributes("style") ?? "", /translateX/);
});

test("a second finger neither moves nor ends the swipe of the first", async () => {
  const view = host(true);
  const push = view.find<HTMLElement>(".kit-push");
  const second = { pointerId: 2, isPrimary: false, clientX: 20, clientY: 300 };

  await push.trigger("pointerdown", { isPrimary: true, pointerId: 1, clientX: 12, clientY: 100 });
  await push.trigger("pointermove", { isPrimary: true, pointerId: 1, clientX: 132, clientY: 100 });
  await push.trigger("pointerdown", second);
  await push.trigger("pointermove", second);
  await push.trigger("pointerup", second);
  assert.match(push.attributes("style") ?? "", /translateX\(120px\)/);
  assert.equal(view.emitted("close"), undefined);

  await push.trigger("pointerup", { isPrimary: true, pointerId: 1, clientX: 132, clientY: 100 });
  assert.equal(view.emitted("close")?.length, 1);
});

test("a page that was never open leaves the focus where it is", async () => {
  const view = host(false);
  const opener = view.find<HTMLElement>("#opener").element;
  opener.focus();
  await flushPromises();
  assert.ok(document.activeElement === opener);
});
