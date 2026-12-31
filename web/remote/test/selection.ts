import App from "#app/App.vue";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import { fakeMac, signedIn } from "#test/fakeMac.ts";
import { fakeStreams } from "#test/fakeStream.ts";
import { flushPromises, mount } from "@vue/test-utils";
import { vi } from "vitest";

type Snapshots = { agents: AgentsSnapshot; prs: PrsSnapshot; machine: MachineSnapshot };

const TABS = { agents: 1, prs: 2, machine: 3 } as const;

/** Opens the signed-in app on the tab of the feed and sends the initial snapshot, if given. */
export async function openFeed<Feed extends keyof Snapshots>(
  feed: Feed,
  wide: boolean,
  initial?: Snapshots[Feed],
) {
  vi.stubGlobal("matchMedia", () => Object.assign(new EventTarget(), { matches: wide }));
  fakeMac({ "/api/session": [signedIn(), signedIn()] });
  const newest = fakeStreams();
  const app = mount(App);
  await flushPromises();

  await app.findAll("nav button")[TABS[feed]]?.trigger("click");
  await flushPromises();

  async function send(snapshot: Snapshots[Feed]) {
    newest().send(feed, snapshot);
    await flushPromises();
  }

  if (initial) {
    await send(initial);
  }

  return {
    app,
    newest,
    send,
    pick: (row: number) => app.findAll(".kit-row button")[row]?.trigger("click"),
    marked: () => app.findAll('.kit-row [aria-current="true"]').map((row) => row.text()),
    detail: () => app.find("section h2").text(),
    sheet: () => app.find("[role=dialog]"),
  };
}
