import {
  Activity,
  BarChart3,
  BookOpen,
  Bell,
  Building2,
  Coins,
  CreditCard,
  FileText,
  FolderKanban,
  Gauge,
  House,
  KeyRound,
  LayoutDashboard,
  Link2,
  MapPin,
  QrCode,
  Receipt,
  ScrollText,
  Server,
  Settings,
  ShieldAlert,
  ShieldCheck,
  UserCog,
  Users,
  Webhook,
  Wallet,
  type LucideIcon,
} from "lucide-react";

export type NavSection = "developer" | "business" | "admin";

export interface NavItem {
  href: string;
  label: string;
  icon: LucideIcon;
  /** `planned` items render an honest "not available yet" page. */
  status: "available" | "planned";
  /** Organization permission needed to see the item (UI hint only — the API enforces). */
  permission?: string;
  summary: string;
  planned?: string[];
}

export const navigation: Record<NavSection, NavItem[]> = {
  developer: [
    {
      href: "/dashboard/developer",
      label: "Overview",
      icon: LayoutDashboard,
      status: "available",
      summary: "Your organisation at a glance.",
    },
    {
      href: "/dashboard/developer/quickstart",
      label: "Quick start",
      icon: BookOpen,
      status: "available",
      summary: "Make your first authenticated request.",
    },
    {
      href: "/dashboard/developer/projects",
      label: "Projects",
      icon: FolderKanban,
      status: "available",
      permission: "projects.read",
      summary: "Integrations with independent credentials and settings.",
    },
    {
      href: "/dashboard/developer/api-keys",
      label: "API keys",
      icon: KeyRound,
      status: "available",
      permission: "api_keys.read",
      summary: "Secret keys across all projects.",
    },
    {
      href: "/dashboard/developer/webhooks",
      label: "Webhooks",
      icon: Webhook,
      status: "available",
      permission: "webhooks.read",
      summary: "Receive signed event notifications at your endpoints.",
      planned: [
        "Per-project, per-environment endpoints",
        "HMAC-SHA256 signed payloads (Kivanta-Signature)",
        "Automatic retries with backoff and a delivery log",
        "Secret rotation",
      ],
    },
    {
      href: "/dashboard/developer/transactions",
      label: "Transactions",
      icon: Receipt,
      status: "available",
      permission: "transactions.read",
      summary: "Collections made through your projects.",
      planned: [
        "MTN MoMo and Airtel Money collections",
        "Normalised statuses with provider references",
        "Filtering, search and export",
      ],
    },
    {
      href: "/dashboard/developer/logs",
      label: "Request logs",
      icon: ScrollText,
      status: "planned",
      permission: "projects.read",
      summary: "API requests made with your keys.",
      planned: [
        "Request and response metadata (secrets redacted)",
        "Filter by project, key, status and request id",
      ],
    },
    {
      href: "/dashboard/developer/notifications",
      label: "Notifications",
      icon: Bell,
      status: "planned",
      permission: "notifications.read",
      summary: "Email and SMS sent through the notifications API.",
      planned: ["Send email and SMS via API", "Templates", "Delivery status per message"],
    },
    {
      href: "/dashboard/developer/credits",
      label: "Credits",
      icon: Coins,
      status: "planned",
      permission: "credits.read",
      summary: "Organisation-owned email and SMS credits.",
      planned: ["Separate email and SMS balances", "Allocation to projects", "Consumption history"],
    },
    {
      href: "/dashboard/developer/usage",
      label: "Usage",
      icon: BarChart3,
      status: "planned",
      permission: "projects.read",
      summary: "API and messaging usage over time.",
      planned: ["Requests, payments and messages per project", "Daily and monthly views"],
    },
    {
      href: "/dashboard/developer/billing",
      label: "Billing",
      icon: CreditCard,
      status: "planned",
      permission: "billing.read",
      summary: "Your Kivanta subscription and invoices.",
      planned: ["Plans and subscription management", "Invoices from Kivanta"],
    },
    {
      href: "/dashboard/developer/team",
      label: "Team",
      icon: Users,
      status: "available",
      permission: "members.read",
      summary: "People in this organisation and their roles.",
    },
    {
      href: "/dashboard/developer/verification",
      label: "Verification",
      icon: ShieldCheck,
      status: "available",
      permission: "organization.read",
      summary: "Verify your organisation to get live access.",
    },
    {
      href: "/dashboard/developer/settings",
      label: "Settings",
      icon: Settings,
      status: "available",
      permission: "organization.read",
      summary: "Organisation profile, members and audit log.",
    },
  ],
  business: [
    {
      href: "/dashboard/business",
      label: "Home",
      icon: House,
      status: "available",
      summary: "Your business at a glance.",
    },
    {
      href: "/dashboard/business/payments",
      label: "Request a payment",
      icon: Wallet,
      status: "available",
      permission: "payments.create",
      summary: "Ask a customer to pay from their phone.",
      planned: [
        "Request payment by phone number",
        "MTN MoMo and Airtel Money",
        "A ready-made payment page",
      ],
    },
    {
      href: "/dashboard/business/transactions",
      label: "Transactions",
      icon: Receipt,
      status: "available",
      permission: "transactions.read",
      summary: "Every payment your business received.",
      planned: ["Status, reference and payer", "Search, filters and export"],
    },
    {
      href: "/dashboard/business/payment-links",
      label: "Payment links",
      icon: Link2,
      status: "available",
      permission: "payments.create",
      summary: "Shareable links customers can pay with.",
      planned: ["Fixed or open amounts", "Expiry and usage limits"],
    },
    {
      href: "/dashboard/business/qr-codes",
      label: "QR codes",
      icon: QrCode,
      status: "available",
      permission: "payments.create",
      summary: "Printable QR codes for in-person payments.",
      planned: ["Per-branch QR codes", "Download as PNG/PDF"],
    },
    {
      href: "/dashboard/business/invoices",
      label: "Invoices",
      icon: FileText,
      status: "available",
      permission: "payments.create",
      summary: "Bill customers and track payment.",
      planned: ["Line items and due dates", "Pay-by-link on every invoice", "Email/SMS delivery"],
    },
    {
      href: "/dashboard/business/notifications",
      label: "Notifications",
      icon: Bell,
      status: "planned",
      permission: "notifications.read",
      summary: "Payment confirmations and customer messages.",
      planned: ["Automatic payment receipts", "Customer reminders"],
    },
    {
      href: "/dashboard/business/credits",
      label: "SMS and email bundles",
      icon: Coins,
      status: "planned",
      permission: "credits.read",
      summary: "SMS and email bundles for messaging your customers.",
      planned: ["Purchase credit packages", "Usage history"],
    },
    {
      href: "/dashboard/business/reports",
      label: "Reports",
      icon: BarChart3,
      status: "available",
      permission: "transactions.read",
      summary: "Payment reports for accounting.",
      planned: ["Daily, weekly and monthly summaries", "CSV export"],
    },
    {
      href: "/dashboard/business/verification",
      label: "Verification",
      icon: ShieldCheck,
      status: "available",
      permission: "organization.read",
      summary: "Verify your business so it can receive payments.",
    },
    {
      href: "/dashboard/business/branches",
      label: "Branches",
      icon: MapPin,
      status: "available",
      permission: "organization.read",
      summary: "Shops, outlets and offices where you take payments.",
    },
    {
      href: "/dashboard/business/team",
      label: "Team",
      icon: Users,
      status: "available",
      permission: "members.read",
      summary: "People with access to this business.",
    },
    {
      href: "/dashboard/business/settings",
      label: "Settings",
      icon: Settings,
      status: "available",
      permission: "organization.read",
      summary: "Business profile, verification and audit log.",
    },
  ],
  admin: [
    {
      href: "/admin",
      label: "Overview",
      icon: Gauge,
      status: "available",
      summary: "Platform at a glance.",
    },
    {
      href: "/admin/organizations",
      label: "Organisations",
      icon: Building2,
      status: "available",
      permission: "platform.organizations.read",
      summary: "Developer and business organizations.",
    },
    {
      href: "/admin/verification",
      label: "Verification",
      icon: ShieldCheck,
      status: "available",
      permission: "platform.verification.review",
      summary: "Review verification submissions.",
      planned: ["Review submitted documents", "Approve or reject with reviewer notes"],
    },
    {
      href: "/admin/users",
      label: "Users",
      icon: Users,
      status: "available",
      permission: "platform.users.read",
      summary: "All platform users.",
    },
    {
      href: "/admin/staff",
      label: "Staff",
      icon: UserCog,
      status: "available",
      permission: "platform.users.read",
      summary: "Kivanta staff and their platform roles.",
    },
    {
      href: "/admin/projects",
      label: "Projects",
      icon: FolderKanban,
      status: "available",
      permission: "platform.organizations.read",
      summary: "Every project, and live-access approval.",
      planned: ["Search by organization or project", "Live-access approval"],
    },
    {
      href: "/admin/audit-logs",
      label: "Audit log",
      icon: Activity,
      status: "available",
      permission: "platform.audit.read",
      summary: "Every security-relevant action across the platform.",
      planned: ["Search by actor, organization and action"],
    },
    {
      href: "/admin/system",
      label: "System",
      icon: Settings,
      status: "available",
      permission: "platform.system.manage",
      summary: "Background processing and system health.",
    },
    {
      href: "/admin/providers",
      label: "Providers",
      icon: Server,
      status: "planned",
      permission: "platform.providers.manage",
      summary: "MTN and Airtel configuration and health.",
      planned: [
        "Per-provider credentials (encrypted)",
        "Health checks based on real provider responses",
        "Enable/disable routing",
      ],
    },
    {
      href: "/admin/transactions",
      label: "Transactions",
      icon: Receipt,
      status: "planned",
      permission: "platform.transactions.read",
      summary: "All payment transactions and attempts.",
      planned: ["Attempts with provider responses", "Reconciliation status"],
    },
    {
      href: "/admin/webhooks",
      label: "Webhooks",
      icon: Webhook,
      status: "planned",
      permission: "platform.system.manage",
      summary: "Webhook delivery across the platform.",
      planned: ["Failure rates per endpoint", "Manual redelivery"],
    },
    {
      href: "/admin/notifications",
      label: "Notifications",
      icon: Bell,
      status: "planned",
      permission: "platform.providers.manage",
      summary: "Email and SMS providers and delivery.",
      planned: ["Provider configuration", "Delivery success rates"],
    },
    {
      href: "/admin/credits",
      label: "Credits",
      icon: Coins,
      status: "planned",
      permission: "platform.pricing.manage",
      summary: "Credit packages and consumption.",
      planned: ["Package pricing", "Platform-wide consumption"],
    },
    {
      href: "/admin/billing",
      label: "Billing",
      icon: CreditCard,
      status: "planned",
      permission: "platform.pricing.manage",
      summary: "Plans, fees and subscriptions.",
      planned: ["Pricing rules", "Subscriptions"],
    },
    {
      href: "/admin/risk",
      label: "Risk",
      icon: ShieldAlert,
      status: "planned",
      permission: "platform.transactions.read",
      summary: "Risk signals and monitoring.",
      planned: ["Velocity and anomaly rules", "Case management"],
    },
  ],
};

export function findNavItem(href: string): NavItem | undefined {
  for (const items of Object.values(navigation)) {
    const item = items.find((i) => i.href === href);
    if (item) return item;
  }
  return undefined;
}

/** Section label for breadcrumbs: the most specific navigation entry matching the path. */
export function sectionFor(section: NavSection, pathname: string): NavItem | undefined {
  return [...navigation[section]]
    .sort((a, b) => b.href.length - a.href.length)
    .find((item) => pathname === item.href || pathname.startsWith(`${item.href}/`));
}

/** UI-only filtering; the API independently enforces every permission. */
export function visibleItems(section: NavSection, permissions: readonly string[]): NavItem[] {
  return navigation[section].filter(
    (item) => !item.permission || permissions.includes(item.permission),
  );
}
