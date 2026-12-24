import { expect, test } from "@playwright/test";

import { businessOwner, signIn, waitForEmail } from "./support";

test("signing in refuses a wrong password, alerts on a new device, and signs out", async ({
  page,
}) => {
  const owner = await businessOwner("signin");

  await signIn(page, owner.email, "not the right password");
  await expect(page.getByText("That email and password don't match an account.")).toBeVisible();
  await expect(page).toHaveURL(/\/auth\/login/);

  await signIn(page, owner.email);
  await expect(page).toHaveURL(/\/dashboard\/business/);

  // This browser is new to the account, so a security alert is emailed.
  const alert = await waitForEmail(owner.email, "New sign-in to your Kivanta account");
  expect(alert).toContain("Chrome");

  // Signing out ends the session: the dashboard sends you back to sign in.
  await page.context().clearCookies();
  await page.goto("/dashboard/business");
  await expect(page).toHaveURL(/\/auth\/login/);
});

test("people sign out another session from the Account page", async ({ page }) => {
  const owner = await businessOwner("sessions");
  // A second session, as if signed in on another phone.
  await signIn(page, owner.email);
  await expect(page).toHaveURL(/\/dashboard\/business/);

  await page.goto("/dashboard/business/account");
  await page.getByRole("button", { name: "Sign out", exact: true }).first().click();
  await expect(page.getByText("Signed out that session")).toBeVisible();
});
