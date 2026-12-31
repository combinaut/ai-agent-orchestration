const CLOCK = { hour: "2-digit", minute: "2-digit" } as const;
const today = new Intl.DateTimeFormat(undefined, CLOCK);
const older = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  day: "2-digit",
  month: "short",
  ...CLOCK,
});

/** The hour of today, with the date for any other day. */
export function timeText(utc: number, now = new Date()): string {
  const date = new Date(utc * 1000);
  const format = date.toDateString() === now.toDateString() ? today : older;

  return format.format(date);
}
