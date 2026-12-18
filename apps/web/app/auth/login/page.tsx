import type { Metadata } from "next";
import { redirect } from "next/navigation";
import { Suspense } from "react";

import { AuthCard } from "@/features/auth/auth-card";
import { LoginForm } from "@/features/auth/login-form";
import { getOptionalSession, homePathFor } from "@/lib/api/server";

export const metadata: Metadata = { title: "Sign in" };

export default async function LoginPage() {
  // Already signed in: no need to fill in the form again.
  const session = await getOptionalSession();
  if (session) redirect(homePathFor(session));
  return (
    <AuthCard
      title="Sign in"
      description="Welcome back to Kivanta."
      footer={{ text: "New to Kivanta?", href: "/auth/register", label: "Create an account" }}
    >
      <Suspense>
        <LoginForm />
      </Suspense>
    </AuthCard>
  );
}
