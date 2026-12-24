import { expect, test } from "@playwright/test";

import { businessOwner, linkIn, PASSWORD, signInAs, waitForEmail } from "./support";

test("people manage email preferences and export their data", async ({ page }) => {
  const owner = await businessOwner("account");
  await signInAs(page.context(), owner);
  await page.goto("/dashboard/business/account");

  // Turning an email off is kept after a reload.
  const payouts = page.getByRole("switch", { name: "Payout results" });
  await expect(payouts).toBeChecked();
  await payouts.click();
  await expect(page.getByText("Payout results emails turned off")).toBeVisible();
  await page.reload();
  await expect(page.getByRole("switch", { name: "Payout results" })).not.toBeChecked();

  // An export is prepared in the background, emailed, then downloadable.
  await page.getByRole("button", { name: "Request export" }).click();
  await waitForEmail(owner.email, "Your Kivanta data export is ready");
  await page.reload();
  const download = page.waitForEvent("download");
  await page.getByRole("button", { name: "Download" }).first().click();
  expect((await download).suggestedFilename()).toMatch(/^kivanta-personal-data-.*\.zip$/);
});

test("an owner closes their organisation, then their account", async ({ page }) => {
  const owner = await businessOwner("closure", "Sarah Achieng");
  await signInAs(page.context(), owner);

  // Closing the account is refused while they're the only owner.
  await page.goto("/dashboard/business/account");
  await page.getByRole("button", { name: "Close account" }).click();
  let dialog = page.getByRole("dialog", { name: "Close your account?" });
  await dialog.getByLabel("Password").fill(PASSWORD);
  await dialog.getByRole("button", { name: "Close my account" }).click();
  await expect(dialog.getByText(`only owner of ${owner.organizationName}`)).toBeVisible();
  await dialog.getByRole("button", { name: "Keep my account" }).click();

  // Close the organisation from Settings: its name must be typed.
  await page.goto("/dashboard/business/settings");
  await page.getByRole("button", { name: "Close organisation" }).click();
  dialog = page.getByRole("dialog", { name: `Close ${owner.organizationName}?` });
  await dialog.getByLabel(`Type ${owner.organizationName} to confirm`).fill(owner.organizationName);
  await dialog.getByLabel("Your password").fill(PASSWORD);
  await dialog.getByRole("button", { name: `Close ${owner.organizationName}` }).click();
  await expect(page).not.toHaveURL(/\/dashboard\/business\/settings/);

  // Now the account closes, signs out, and a confirmation is emailed.
  await page.goto("/account");
  await page.getByRole("button", { name: "Close account" }).click();
  dialog = page.getByRole("dialog", { name: "Close your account?" });
  await dialog.getByLabel("Password").fill(PASSWORD);
  await dialog.getByRole("button", { name: "Close my account" }).click();
  await expect(page).toHaveURL(/\/auth\/login\?closed=1/);
  await expect(page.getByText("Your account is closed")).toBeVisible();
  const text = await waitForEmail(owner.email, "Your Kivanta account is closed");
  expect(linkIn(text, "/contact")).toBe("/contact");
});
