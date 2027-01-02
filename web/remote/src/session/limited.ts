/** Like `fetch`, but gives up after `limit` ms or when `control` is aborted. */
export async function limited(
  path: string,
  { limit, control = new AbortController(), ...init }: Limited,
): Promise<Response> {
  const timer = setTimeout(() => control.abort(), limit);

  try {
    const response = await fetch(path, { ...init, cache: "no-store", signal: control.signal });
    const body = await response.blob();

    return new Response(body.size ? body : null, {
      status: response.status,
      headers: response.headers,
    });
  } finally {
    clearTimeout(timer);
  }
}

export interface Limited extends Omit<RequestInit, "signal" | "cache"> {
  limit: number;
  control?: AbortController;
}
