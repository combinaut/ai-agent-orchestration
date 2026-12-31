const TAB_NAMES = ["todo", "agents", "prs", "machine", "safety"] as const;

export type TabName = (typeof TAB_NAMES)[number];

export const tabHere = (): TabName =>
  TAB_NAMES.find((name) => location.pathname === `/${name}`) ?? "todo";

export const isPairHere = () => location.pathname === "/pair";

/** Names the open view in the address bar without a page load. */
export const showAddress = (path: "" | "pair" | TabName) =>
  history.replaceState(null, "", `/${path}`);
