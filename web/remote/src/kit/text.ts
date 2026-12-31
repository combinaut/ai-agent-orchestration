export function capitalize(text: string): string {
  const [first, ...rest] = [...text];

  return first ? `${first.toUpperCase()}${rest.join("")}` : "";
}
