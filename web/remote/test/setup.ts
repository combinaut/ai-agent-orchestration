import { beforeEach } from "vitest";

beforeEach(() => history.replaceState(null, "", "/"));

// The MutationObserver of happy-dom has no type tag, so Vue would wrap it in a proxy.
Object.defineProperty(MutationObserver.prototype, Symbol.toStringTag, {
  configurable: true,
  value: "MutationObserver",
});

// happy-dom reports the promise of a cancelled animation as unhandled; browsers do not.
const { animate } = Element.prototype;
Element.prototype.animate = function start(...way) {
  const animation = animate.apply(this, way);
  animation.finished.catch(() => {});

  return animation;
};
