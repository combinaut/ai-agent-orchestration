import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { MachineSnapshot } from "#app/types/MachineSnapshot.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { signedIn } from "#test/fakeMac.ts";
import { flushPromises, type VueWrapper } from "@vue/test-utils";
import { openApp } from "#test/openApp.ts";

type Snapshots = {
  todo: TodoSnapshot;
  agents: AgentsSnapshot;
  prs: PrsSnapshot;
  machine: MachineSnapshot;
};

const TABS = { todo: 0, agents: 1, prs: 2, machine: 3 } as const;

async function goFeed(
  app: Awaited<ReturnType<typeof openApp>>["app"],
  feed: keyof Snapshots,
  wide: boolean,
) {
  if (!TABS[feed]) {
    return;
  }

  await app.findAll("nav button")[TABS[feed]]?.trigger("click");
  await flushPromises();

  if (feed === "machine" && !wide) {
    await app.findAll(".kit-row button")[0]?.trigger("click");
    await flushPromises();
  }
}

/** Machine and Safety have their rows on a page over More. */
export const listOf = (app: VueWrapper) =>
  app.find(".kit-push-open .kit-row").exists() ? ".kit-push-open" : ".kit-app";

/** Opens the signed-in app on the screen of the feed and sends the initial snapshot, if given. */
export async function openFeed<Feed extends keyof Snapshots>(
  feed: Feed,
  wide: boolean,
  initial?: Snapshots[Feed],
) {
  const { app, newest } = await openApp({ "/api/session": [signedIn()] }, { wide });
  await goFeed(app, feed, wide);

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
    pick: (row: number) => app.findAll(`${listOf(app)} .kit-row > button`)[row]?.trigger("click"),
    marked: () => app.findAll('.kit-row [aria-current="true"]').map((row) => row.text()),
    detail: () => app.find("section h2").text(),
    sheet: () => app.find("[role=dialog]"),
    push: () => app.find(".kit-push"),
  };
}
