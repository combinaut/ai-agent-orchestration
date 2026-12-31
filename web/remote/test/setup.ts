import { beforeEach } from "vitest";

beforeEach(() => history.replaceState(null, "", "/"));

// Vue wraps an object in a proxy unless it has a type tag, as every browser class has.
Object.defineProperty(MutationObserver.prototype, Symbol.toStringTag, {
  configurable: true,
  value: "MutationObserver",
});
