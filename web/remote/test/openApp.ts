import App from "#app/App.vue";
import { fakeMac } from "#test/fakeMac.ts";
import { fakeStreams } from "#test/fakeStream.ts";
import { flushPromises, mount } from "@vue/test-utils";
import { vi } from "vitest";

interface Options {
  wide?: boolean;
  attachTo?: HTMLElement;
}

/** Mounts the app on a fake Mac and fake streams; `wide` answers every media query. */
export async function openApp(
  replies: Parameters<typeof fakeMac>[0],
  { wide, attachTo }: Options = {},
) {
  if (wide !== undefined) {
    vi.stubGlobal("matchMedia", () => Object.assign(new EventTarget(), { matches: wide }));
  }

  const newest = fakeStreams();
  const mac = fakeMac(replies);
  const app = mount(App, attachTo ? { attachTo } : {});
  await flushPromises();

  return { app, mac, newest };
}
