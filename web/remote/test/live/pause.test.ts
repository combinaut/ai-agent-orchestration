import LivePause from "#app/live/LivePause.vue";
import { mount } from "@vue/test-utils";
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

afterEach(() => vi.restoreAllMocks());

test("only a page that stopped trying offers a reload", async () => {
  const reload = vi.spyOn(location, "reload").mockImplementation(() => {});
  const pause = { text: "Live updates stopped.", reload: false };
  const banner = mount(LivePause, { props: { pause } });
  assert.equal(banner.find("button").exists(), false);
  assert.equal(banner.find(".kit-banner").exists(), false);

  await banner.setProps({ pause: { ...pause, reload: true } });
  assert.equal(banner.find(".kit-banner").exists(), true);
  await banner.find("button").trigger("click");
  assert.equal(reload.mock.calls.length, 1);
});
