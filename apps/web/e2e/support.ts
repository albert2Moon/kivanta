import { type BrowserContext, expect, type Page } from "@playwright/test";

export const API_URL = process.env.E2E_API_URL ?? "http://localhost:4000";
export const MAILPIT_URL = process.env.E2E_MAILPIT_URL ?? "http://localhost:8025";
export const BASE_URL = process.env.E2E_BASE_URL ?? "http://localhost:3000";
export const PASSWORD = "correct horse battery staple";

/** A fresh address for this run, e.g. `e2e-signup-k3j9x@example.com`. */
export function uniqueEmail(label: string) {
  const suffix = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
  return `e2e-${label}-${suffix}@example.com`;
}

/** Calls the API directly, waiting out the sign-in rate limit if it's hit. */
async function api<T>(method: string, path: string, body?: unknown, token?: string): Promise<T> {
  for (let attempt = 0; ; attempt++) {
    const res = await fetch(`${API_URL}${path}`, {
      method,
      headers: {
        ...(body ? { "content-type": "application/json" } : {}),
        ...(token ? { authorization: `Bearer ${token}` } : {}),
      },
      body: body ? JSON.stringify(body) : undefined,
    });
    if (res.status === 429 && attempt < 3) {
      const wait = Number(res.headers.get("retry-after") ?? "30");
      await new Promise((r) => setTimeout(r, (wait + 1) * 1000));
      continue;
    }
    const text = await res.text();
    if (!res.ok) throw new Error(`${method} ${path} → ${res.status}: ${text}`);
    return (text ? JSON.parse(text) : {}) as T;
  }
}

export interface Account {
  email: string;
  token: string;
  organizationId: string;
  organizationName: string;
}

async function register(email: string, fullName: string) {
  const res = await api<{ data: { token: string } }>("POST", "/v1/auth/register", {
    email,
    full_name: fullName,
    password: PASSWORD,
  });
  return res.data.token;
}

async function onboard(token: string, accountType: "business" | "developer", data: object) {
  await api(
    "PUT",
    "/v1/onboarding",
    { account_type: accountType, current_step: "review", data },
    token,
  );
  const res = await api<{ data: { organization: { id: string; name: string } } }>(
    "POST",
    "/v1/onboarding/complete",
    undefined,
    token,
  );
  return res.data.organization;
}

/** A signed-up business owner, created through the API. */
export async function businessOwner(label: string, fullName = "Grace Nalongo"): Promise<Account> {
  const email = uniqueEmail(label);
  const token = await register(email, fullName);
  const name = `E2E Shop ${email.split("-").at(-1)!.split("@")[0]}`;
  const org = await onboard(token, "business", {
    business_name: name,
    registration_type: "limited_company",
    category: "Retail",
    country_code: "UG",
    business_email: email,
    business_phone: "+256700000000",
    address: "Plot 1, Kampala Road",
    representative_name: fullName,
  });
  return { email, token, organizationId: org.id, organizationName: org.name };
}

/** Puts an API session into the browser, as signing in would. */
export async function signInAs(context: BrowserContext, account: { token: string }) {
  await context.addCookies([
    {
      name: "kv_session",
      value: account.token,
      url: BASE_URL,
      httpOnly: true,
      sameSite: "Lax",
    },
  ]);
}

interface MailSummary {
  ID: string;
  Subject: string;
  To: { Address: string }[];
}

/** Waits for an email to `to` whose subject contains `subject`; returns its text. */
export async function waitForEmail(to: string, subject: string | RegExp): Promise<string> {
  const matches = (s: string) =>
    typeof subject === "string" ? s.includes(subject) : subject.test(s);
  let found: MailSummary | undefined;
  await expect
    .poll(
      async () => {
        const res = await fetch(
          `${MAILPIT_URL}/api/v1/search?query=${encodeURIComponent(`to:"${to}"`)}`,
        );
        const body = (await res.json()) as { messages: MailSummary[] };
        found = body.messages.find((m) => matches(m.Subject));
        return Boolean(found);
      },
      { message: `email to ${to} about "${subject}"`, timeout: 30_000, intervals: [500, 1000] },
    )
    .toBe(true);
  const res = await fetch(`${MAILPIT_URL}/api/v1/message/${found!.ID}`);
  return ((await res.json()) as { Text: string }).Text;
}

/** The first link in an email's text that starts with `prefix`, made relative to the app. */
export function linkIn(text: string, prefix: string): string {
  const url = text.match(
    new RegExp(`${prefix.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}[^\\s)>"]*`),
  )?.[0];
  if (!url) throw new Error(`no ${prefix} link in:\n${text}`);
  const parsed = new URL(url, BASE_URL);
  return `${parsed.pathname}${parsed.search}`;
}

/** Fills the sign-in form. */
export async function signIn(page: Page, email: string, password = PASSWORD) {
  await page.goto("/auth/login");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
}
