import type { Metadata } from "next";
import { Suspense } from "react";

import { AuthCard } from "@/features/auth/auth-card";
import { RegisterForm } from "@/features/auth/register-form";

export const metadata: Metadata = { title: "Create account" };

export default function RegisterPage() {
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
