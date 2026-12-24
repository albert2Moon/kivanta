import type { Route } from "next";
import Link from "next/link";
import { redirect } from "next/navigation";

import { Providers } from "@/components/providers/providers";
import { Button } from "@/components/ui/button";
import { AccountView } from "@/features/account/account-view";
import { getSession, homePathFor } from "@/lib/api/server";

/**
 * A stable link for emails: the Account page of the person's workspace. People
 * without one (not onboarded yet, or their only organisation was closed) get
 * the Account page here, so they can still export their data or close it.
 */
export default async function AccountRedirect() {
  const session = await getSession();
  if (!session) redirect("/auth/login?next=/account");
  const home = homePathFor(session);
  if (home !== "/onboarding") redirect(`${home}/account` as Route);
  return (
    <Providers>
      <main className="mx-auto grid w-full max-w-3xl gap-6 px-4 py-8 sm:py-12">
        <div>
          <Button variant="outline" render={<Link href="/onboarding" />} nativeButton={false}>
            Set up an organisation
          </Button>
        </div>
        <AccountView user={session.user} mfaRequired={false} />
      </main>
    </Providers>
  );
}
