import { bandOf, rowsOf } from "#app/agents/words.ts";
import { isFresh } from "#app/prs/words.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";

/** The group colour of the owner, only when exactly one agent has that name. */
export function bandFor(item: TodoItem, agents?: AgentsSnapshot): number | undefined {
  const [agent, ...more] = agents ? rowsOf(agents).filter(({ name }) => name === item.owner) : [];

  return agent && more.length === 0 ? bandOf(agent) : undefined;
}

/** The pull request a merge asks for, only from a list that is up to date. */
export function prFor({ kind }: TodoItem, prs?: PrsSnapshot, paused = false): PrItem | undefined {
  if (kind.kind !== "Merge" || !prs || !isFresh(prs, paused)) {
    return undefined;
  }

  return prs.items.find(({ url }) => url === kind.data.pr_url);
}
