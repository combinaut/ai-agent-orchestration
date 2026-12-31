import KitPush from "#app/kit/KitPush.vue";
import { enableAutoUnmount, mount } from "@vue/test-utils";
import { kApp } from "konsta/vue";
import assert from "node:assert/strict";
import { afterEach, test } from "vitest";
import { defineComponent, h } from "vue";

enableAutoUnmount(afterEach);

function host(opened = false) {
  const Wrapper = defineComponent({
    props: { opened: Boolean },
    emits: ["close"],
    setup(props, { emit }) {
      return () =>
        h(kApp, { theme: "ios" }, () => [
          h("button", { id: "opener" }, "Open"),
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
  assert.equal(document.activeElement, view.find("h2").element);
  assert.equal(view.find(".kit-push").attributes("inert"), undefined);
  assert.equal(view.find(".kit-push-back-pill.k-glass").exists(), true);

  await view.setProps({ opened: false });
  await view.vm.$nextTick();
  assert.equal(document.activeElement, opener);
  assert.notEqual(view.find(".kit-push").attributes("inert"), undefined);
});

test("back button, Escape, and left-edge swipe close the pushed page", async () => {
  const view = host(true);
  const push = view.find(".kit-push");

  await push.find("button.kit-push-back").trigger("click");
  await push.trigger("keydown", { key: "Escape" });
  assert.equal(view.emitted("close")?.length, 2);

  await push.trigger("pointerdown", { clientX: 150, clientY: 100 });
  await push.trigger("pointermove", { clientX: 280, clientY: 100 });
  await push.trigger("pointerup", { clientX: 280, clientY: 100 });
  assert.equal(view.emitted("close")?.length, 2);

  await push.trigger("pointerdown", { clientX: 12, clientY: 100 });
  await push.trigger("pointermove", { clientX: 50, clientY: 100 });
  await push.trigger("pointerup", { clientX: 50, clientY: 100 });
  assert.equal(view.emitted("close")?.length, 2);

  await push.trigger("pointerdown", { clientX: 12, clientY: 100 });
  await push.trigger("pointermove", { clientX: 12, clientY: 140 });
  await push.trigger("pointermove", { clientX: 120, clientY: 140 });
  await push.trigger("pointerup", { clientX: 120, clientY: 140 });
  assert.equal(view.emitted("close")?.length, 2);

  await push.trigger("pointerdown", { clientX: 12, clientY: 100 });
  await push.trigger("pointermove", { clientX: 120, clientY: 105 });
  await push.trigger("pointerup", { clientX: 120, clientY: 105 });
  assert.equal(view.emitted("close")?.length, 3);
});
