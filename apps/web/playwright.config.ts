import { defineConfig, devices } from "@playwright/test";

/**
 * End-to-end workflow tests. They drive the real stack: the web app
 * (E2E_BASE_URL, default :3000), the Rust API and worker (E2E_API_URL,
 * default :4000) and Mailpit for emails (E2E_MAILPIT_URL, default :8025).
 * Start everything first (`docker compose up -d`, `./scripts/dev-backend.sh`,
 * `pnpm dev`), then run `pnpm e2e`. Each test signs up its own users with
 * unique emails, so the suite can run against a database that has other data.
 */
export default defineConfig({
  testDir: "./e2e",
  timeout: 60_000,
  expect: { timeout: 15_000 },
  // Sign-up and sign-in are rate limited per IP address; one at a time keeps
  // the suite well under the limit.
  workers: 1,
  fullyParallel: false,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? "github" : "list",
  use: {
    baseURL: process.env.E2E_BASE_URL ?? "http://localhost:3000",
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [
    {
      name: "chrome",
      use: {
        ...devices["Desktop Chrome"],
        // A locally installed Chrome; set E2E_BROWSER=chromium to use
        // Playwright's own build (`npx playwright install chromium`).
        channel: process.env.E2E_BROWSER === "chromium" ? undefined : "chrome",
      },
    },
  ],
});
