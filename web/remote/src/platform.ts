export type Look = "ios" | "material";

/** Picks only the look and words, never a right. An iPad names itself a Mac. */
export function lookOf(userAgent: string): Look {
  return userAgent.includes("Android") ? "material" : "ios";
}
