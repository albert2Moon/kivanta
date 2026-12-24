import { expect, test } from "@playwright/test";

import { businessOwner, linkIn, PASSWORD, signInAs, uniqueEmail, waitForEmail } from "./support";

test("an owner invites a teammate who signs up and joins", async ({ page, browser }) => {
  const owner = await businessOwner("team-owner");
  const teammate = uniqueEmail("team-member");
  await signInAs(page.context(), owner);

  await page.goto("/dashboard/business/team");
  await page.getByRole("button", { name: "Invite member" }).click();
  const dialog = page.getByRole("dialog", { name: "Invite a member" });
  await dialog.getByLabel("Email").fill(teammate);
  await dialog.getByRole("button", { name: /invit/i }).click();
  await expect(page.getByText(`Invitation sent to ${teammate}`)).toBeVisible();

  // The teammate opens the emailed link in their own browser.
  const text = await waitForEmail(teammate, owner.organizationName);
  const invited = await browser.newContext();
  const invitee = await invited.newPage();
  await invitee.goto(linkIn(text, "/invitations/accept"));
  await invitee.getByText("Create account and join").click();
  await invitee.getByLabel("Full name").fill("Peter Mugisha");
  await expect(invitee.getByLabel("Work email")).toHaveValue(teammate);
  await invitee.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await invitee.getByLabel("Confirm password").fill(PASSWORD);
  await invitee.getByRole("button", { name: "Create account" }).click();
  await invitee.getByRole("button", { name: `Join ${owner.organizationName}` }).click();
  await expect(invitee).toHaveURL(/\/dashboard\/business/);
  await invited.close();

  // The owner sees them on the team.
  await page.reload();
  await expect(page.getByText("Peter Mugisha")).toBeVisible();
});
