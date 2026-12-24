import { expect, test } from "@playwright/test";

import { linkIn, PASSWORD, uniqueEmail, waitForEmail } from "./support";

test("a developer signs up, onboards and confirms their email", async ({ page }) => {
  const email = uniqueEmail("signup");

  await page.goto("/auth/register");
  await page.getByLabel("Full name").fill("Daniel Okello");
  await page.getByLabel("Work email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.getByLabel("Confirm password").fill(PASSWORD);
  await page.getByRole("button", { name: "Create account" }).click();

  await expect(page.getByRole("heading", { name: "How will you use Kivanta?" })).toBeVisible();
  await page.getByText("I'm a developer").click();

  await expect(page).toHaveURL(/\/onboarding\/developer/);
  await page.getByLabel("Phone number").fill("+256772418093");
  await page.getByLabel("What will you build?").fill("School fees collection");
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page).toHaveURL(/\/onboarding\/organization/);
  await page.getByLabel("Organisation or company name").fill("Okello Labs");
  await page.getByLabel("First project name").fill("Mezora");
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page).toHaveURL(/\/onboarding\/verification/);
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page).toHaveURL(/\/onboarding\/complete/);
  await expect(page.getByText("Okello Labs").first()).toBeVisible();
  await page.getByRole("button", { name: "Finish setup" }).click();
  await expect(page).toHaveURL(/\/dashboard\/developer/);

  // The welcome email's link confirms the address.
  const text = await waitForEmail(email, /confirm/i);
  await page.goto(linkIn(text, "/auth/verify-email"));
  await page.getByRole("button", { name: "Confirm my email" }).click();
  await expect(page.getByText("Your email is confirmed")).toBeVisible();
});
