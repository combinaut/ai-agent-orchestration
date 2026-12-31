import { mount } from "@vue/test-utils";
import { kApp } from "konsta/vue";
import type { VNode } from "vue";

/** Konsta parts read their look from the app around them. */
export function mountInApp(part: () => VNode) {
  return mount(kApp, { props: { theme: "ios" }, slots: { default: part } });
}
