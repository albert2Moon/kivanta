import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { Logo } from "@/components/brand/logo";
import { TestBand } from "@/components/kivanta/test-mode";
import { Checkout } from "@/features/checkout/checkout";
import { serverApi } from "@/lib/api/server";

export const metadata: Metadata = { title: "Pay", robots: { index: false } };

/** Public checkout for a payment link or branch QR code. No account needed. */
export default async function PayPage({ params }: { params: Promise<{ slug: string }> }) {
  const { slug } = await params;
  const api = await serverApi();
  const { data } = await api.GET("/v1/public/payment-links/{slug}", {
    params: { path: { slug } },
  });
  if (!data) notFound();
  const link = data.data;
  return (
    <div className="min-h-dvh bg-background">
      {link.test_mode ? <TestBand /> : null}
      <main className="mx-auto grid w-full max-w-md gap-6 px-4 py-10">
        <Logo />
        <Checkout slug={slug} link={link} />
        <p className="text-caption text-muted-foreground">
          Payments are processed by the mobile money provider. Kivanta never asks for your PIN; you
          enter it only on your own phone.
        </p>
      </main>
    </div>
  );
}
