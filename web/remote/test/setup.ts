import { beforeEach } from "vitest";

beforeEach(() => history.replaceState(null, "", "/"));

// The MutationObserver of happy-dom has no type tag, so Vue would wrap it in a proxy.
Object.defineProperty(MutationObserver.prototype, Symbol.toStringTag, {
  configurable: true,
  value: "MutationObserver",
});
