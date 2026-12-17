import { PageHeader } from "@/components/kivanta/page-header";
import { ReviewQueue } from "@/features/verification/review-queue";

export default function AdminVerificationPage() {
  return (
    <>
      <PageHeader
        title="Verification"
        description="Check each organisation's documents, then approve or reject. Oldest submissions first."
      />
      <ReviewQueue />
    </>
  );
}
