import type { PluginAPI } from "tailwindcss/plugin";

/** Here a list and its detail stand side by side. */
export const WIDE = "(width >= 700px) and (height >= 500px)";
const LOW = "(height < 500px) and (orientation: landscape)";

/** Gives the styles `wide` and `low`, for a phone held sideways, and their opposites. */
export default function layouts({ addVariant }: PluginAPI) {
  addVariant("wide", `@media ${WIDE}`);
  addVariant("slim", `@media not (${WIDE})`);
  addVariant("low", `@media ${LOW}`);
  addVariant("tall", `@media not (${LOW})`);
}
