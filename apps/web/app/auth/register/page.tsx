import type { Metadata } from "next";
import { redirect } from "next/navigation";
import { Suspense } from "react";

import { AuthCard } from "@/features/auth/auth-card";
import { RegisterForm } from "@/features/auth/register-form";
import { getOptionalSession, homePathFor } from "@/lib/api/server";

export const metadata: Metadata = { title: "Create account" };

export default async function RegisterPage() {
  // Already signed in: go back to the workspace instead of a new account form.
  const session = await getOptionalSession();
  if (session) redirect(homePathFor(session));
  return (
    <AuthCard
      title="Create your account"
      description="For developers and businesses."
      footer={{ text: "Already have an account?", href: "/auth/login", label: "Sign in" }}
    >
      <Suspense>
        <RegisterForm />
      </Suspense>
    </AuthCard>
  );
}
