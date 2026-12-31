import { mount } from "@vue/test-utils";
import { kApp } from "konsta/vue";
import type { VNode } from "vue";

// Vue wraps an object in a proxy unless it has a type tag, as every browser class has.
Object.defineProperty(MutationObserver.prototype, Symbol.toStringTag, {
  configurable: true,
  value: "MutationObserver",
});

/** Konsta parts read their look from the app around them. */
export function mountInApp(part: () => VNode) {
  return mount(kApp, { props: { theme: "ios" }, slots: { default: part } });
}
