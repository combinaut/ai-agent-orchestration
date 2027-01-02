import { agentNamed, bandOf } from "#app/agents/words.ts";
import { isFresh } from "#app/prs/words.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";

/** The group colour of the owner, only when exactly one agent has that name. */
export function bandFor({ owner }: { owner: string }, agents?: AgentsSnapshot): number | undefined {
  const agent = agentNamed(owner, agents);

  return agent && bandOf(agent);
}

/** The agent row id for an owner, only when exactly one agent has that name. */
export function agentIdFor(
  { owner }: { owner: string },
  agents?: AgentsSnapshot,
): string | undefined {
  return agentNamed(owner, agents)?.id;
}

/** The pull request a merge asks for, only from a list that is up to date. */
export function prFor({ kind }: TodoItem, prs?: PrsSnapshot, paused = false): PrItem | undefined {
  if (kind.kind !== "Merge" || !prs || !isFresh(prs, paused)) {
    return undefined;
  }

  return prs.items.find(({ url }) => url === kind.data.pr_url);
}

/** Returns a normalized HTTPS URL without embedded credentials, or nothing. */
export function safeHttpsUrl(raw?: string): string | undefined {
  if (!raw) {
    return undefined;
  }

  try {
    const parsed = new URL(raw);

    return parsed.protocol === "https:" && !parsed.username && !parsed.password
      ? parsed.href
      : undefined;
  } catch {
    return undefined;
  }
}
