"use client";

import { createKivantaClient } from "@kivanta/api-client";

/**
 * Browser API client. Requests go to the same-origin BFF proxy (`/api/proxy`),
 * which attaches the HttpOnly session cookie server-side. The browser never sees
 * the session token or calls the Rust API directly.
 */
export const browserApi = createKivantaClient({ baseUrl: "/api/proxy" });
