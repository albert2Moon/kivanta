import { PageHeader } from "@/components/kivanta/page-header";
import { ContactInbox } from "@/features/admin/contact-inbox";

export default function AdminContactRequestsPage() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Contact messages"
        description="Messages from the website's contact form. Reply by email, then mark them handled."
      />
      <ContactInbox />
    </div>
  );
}
