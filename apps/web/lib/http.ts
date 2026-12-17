import { ApiRequestError } from "@kivanta/api-client";

/** POSTs JSON to a same-origin route and throws ApiRequestError on failure. */
export async function postJson<T>(url: string, body: unknown): Promise<T> {
  let response: Response;
  try {
    response = await fetch(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
    });
  } catch {
    throw new ApiRequestError(
      0,
      "network_error",
      "Could not reach Kivanta. Check your connection and try again.",
    );
  }
  const json: unknown = await response.json().catch(() => null);
  if (!response.ok) throw ApiRequestError.from(response.status, json);
  return json as T;
}

/** Accept only same-site relative redirect targets (prevents open redirects). */
export function safeNextPath(next: string | null | undefined, fallback = "/onboarding"): string {
  if (!next || !next.startsWith("/") || next.startsWith("//") || next.startsWith("/\\"))
    return fallback;
  return next;
}

/** Applies API field errors (e.g. `email`, `data.phone`) to a react-hook-form instance. */
export function applyFieldErrors(
  error: unknown,
  setError: (name: never, error: { message: string }) => void,
  map: (field: string) => string | undefined = (f) => f,
): boolean {
  if (!(error instanceof ApiRequestError) || error.details.length === 0) return false;
  let applied = false;
  for (const detail of error.details) {
    const name = map(detail.field);
    if (name) {
      setError(name as never, { message: detail.message });
      applied = true;
    }
  }
  return applied;
}
