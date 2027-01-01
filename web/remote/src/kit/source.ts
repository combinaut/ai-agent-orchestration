import type { PrsStatus } from "#app/types/PrsStatus.ts";

interface Source {
  captured_utc: number;
  status: PrsStatus;
}

export const isStale = ({ status }: Pick<Source, "status">) => status.kind !== "Live";

/** When the shown data was read. A source without data has no time. */
export function updatedOf({ status, captured_utc }: Source): number | undefined {
  switch (status.kind) {
    case "Live": {
      return captured_utc;
    }
    case "Stale": {
      return status.data.last_ok_utc;
    }
    case "Unavailable":
    case "Unconfigured": {
      return undefined;
    }
  }
}
