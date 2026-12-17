"use client";

import type { PaymentLink } from "@kivanta/api-client";
import { MapPin, QrCode as QrIcon } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { toast } from "sonner";

import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Skeleton } from "@/components/ui/skeleton";
import { QrDialog } from "@/features/business-payments/links-view";
import { useBranches, usePaymentLinkMutations } from "@/features/business-payments/queries";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";

export function QrCodesView() {
  const { organization } = useActiveMembership();
  const verified = organization.verification_status === "verified";
  const canCreate = useCan("payments.create");
  const branches = useBranches(organization.id);
  const { branchQr } = usePaymentLinkMutations(organization.id);
  const [shown, setShown] = useState<PaymentLink | null>(null);
  const active = branches.data?.filter((b) => b.status === "active") ?? [];

  const show = async (branchId: string) => {
    try {
      setShown(await branchQr.mutateAsync(branchId));
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "The QR code couldn't be loaded.");
    }
  };

  return (
    <div className="grid gap-6">
      <PageHeader
        title="QR codes"
        label={verified ? undefined : <TestDataLabel />}
        description="One QR code per branch. Customers scan it, enter the amount and approve on their phone. Payments show the branch they were made at."
      />
      {branches.isPending ? (
        <Skeleton className="h-32" />
      ) : branches.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{branches.error.message}</AlertDescription>
        </Alert>
      ) : active.length === 0 ? (
        <Empty className="border border-border">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <MapPin />
            </EmptyMedia>
            <EmptyTitle>Add a branch first</EmptyTitle>
            <EmptyDescription>Each branch gets its own QR code.</EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button render={<Link href="/dashboard/business/branches" />} nativeButton={false}>
              Add branch
            </Button>
          </EmptyContent>
        </Empty>
      ) : (
        <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
          {active.map((branch) => (
            <Card key={branch.id}>
              <CardHeader>
                <CardTitle>{branch.name}</CardTitle>
                <CardDescription>{branch.location}</CardDescription>
              </CardHeader>
              <CardContent>
                <Button
                  variant="outline"
                  disabled={!canCreate || branchQr.isPending}
                  onClick={() => show(branch.id)}
                >
                  <QrIcon data-icon="inline-start" /> Show QR code
                </Button>
              </CardContent>
            </Card>
          ))}
        </div>
      )}
      <QrDialog link={shown} onClose={() => setShown(null)} />
    </div>
  );
}
