import type { User } from "@kivanta/api-client";

import { PageHeader } from "@/components/kivanta/page-header";
import {
  AccountProfileForm,
  ChangeEmailCard,
  ChangePasswordForm,
  SessionsCard,
  TwoFactorCard,
} from "@/features/account/account-forms";
import { EmailPreferencesCard } from "@/features/account/email-preferences-card";
import { CloseAccountCard, ExportsCard } from "@/features/data/data-cards";

/**
 * The signed-in person's own account (not the organisation's settings).
 * Two-factor is recommended for everyone and required only for Control staff.
 */
export function AccountView({ user, mfaRequired }: { user: User; mfaRequired: boolean }) {
  return (
    <>
      <PageHeader
        title="Account"
        description="Your own sign-in details and security. These apply in every organisation you belong to."
      />
      <div className="grid max-w-3xl gap-6">
        <AccountProfileForm user={user} />
        <ChangeEmailCard email={user.email} />
        <EmailPreferencesCard />
        <section id="security" className="grid scroll-mt-20 gap-6">
          <TwoFactorCard required={mfaRequired} />
          <ChangePasswordForm />
          <SessionsCard />
        </section>
        <section id="data" className="grid scroll-mt-20 gap-6">
          <ExportsCard />
          <CloseAccountCard mfaEnabled={user.mfa_enabled} />
        </section>
      </div>
    </>
  );
}
