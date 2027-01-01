import type { PluginAPI } from "tailwindcss/plugin";

/** Here a list and its detail stand side by side. */
export const WIDE = "(width >= 700px) and (height >= 500px)";

/** Gives the styles `wide`, its opposite `slim`, and `low` for a phone held sideways. */
export default function layouts({ addVariant }: PluginAPI) {
  addVariant("wide", `@media ${WIDE}`);
  addVariant("slim", `@media not (${WIDE})`);
  addVariant("low", "@media (height < 500px) and (orientation: landscape)");
}
