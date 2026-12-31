/** Focuses the row that opened a detail, or the list when that row is gone. */
export function returnFocus(row: Element | null, list?: HTMLElement | null) {
  if (!row) {
    return;
  }

  const target = row instanceof HTMLElement && row.isConnected ? row : list;
  target?.focus({ preventScroll: true });
}
