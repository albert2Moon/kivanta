import "server-only";

import { unwrap } from "@kivanta/api-client";

import { serverApi } from "@/lib/api/server";

export async function adminOrganizations() {
  const api = await serverApi();
  return unwrap(await api.GET("/v1/admin/organizations", { params: { query: { limit: 200 } } }));
}

export async function adminUsers() {
  const api = await serverApi();
  return unwrap(await api.GET("/v1/admin/users", { params: { query: { limit: 200 } } }));
}

export async function adminOutboxStats() {
  const api = await serverApi();
  return unwrap(await api.GET("/v1/admin/system/outbox"));
}

export async function adminVerificationQueue() {
  const api = await serverApi();
  return unwrap(
    await api.GET("/v1/admin/verifications", { params: { query: { status: "waiting" } } }),
  );
}
