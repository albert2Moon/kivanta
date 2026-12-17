import { z } from "zod";

import { countries } from "@/lib/countries";

export type AccountType = "developer" | "business";
export type StepKey = "profile" | "organization" | "verification" | "review";

export interface FieldDef {
  name: string;
  label: string;
  type: "text" | "email" | "tel" | "textarea" | "select";
  min: number;
  max: number;
  hint?: string;
  autoComplete?: string;
  options?: readonly { value: string; label: string }[];
}

export interface StepDef {
  key: StepKey;
  label: string;
  href:
    | "/onboarding/developer"
    | "/onboarding/business"
    | "/onboarding/organization"
    | "/onboarding/verification"
    | "/onboarding/complete";
  title: string;
  description: string;
  fields: FieldDef[];
}

const countryOptions = countries.map((c) => ({ value: c.code, label: c.name }));

export const registrationTypes = [
  { value: "sole_proprietorship", label: "Sole proprietorship" },
  { value: "partnership", label: "Partnership" },
  { value: "limited_company", label: "Limited company" },
  { value: "ngo", label: "NGO / non-profit" },
  { value: "other", label: "Other" },
] as const;

export const categories = [
  "Retail",
  "Food and hospitality",
  "Professional services",
  "Education",
  "Health",
  "Transport and logistics",
  "Agriculture",
  "Technology",
  "Non-profit",
  "Other",
].map((c) => ({ value: c, label: c }));

const verificationStep: StepDef = {
  key: "verification",
  label: "Verification",
  href: "/onboarding/verification",
  title: "Verification",
  description: "How verification works and what it enables.",
  fields: [],
};

const reviewStep: StepDef = {
  key: "review",
  label: "Review",
  href: "/onboarding/complete",
  title: "Review and finish",
  description: "Check your details. Your organisation is created when you finish.",
  fields: [],
};

export const steps: Record<AccountType, StepDef[]> = {
  developer: [
    {
      key: "profile",
      label: "Your details",
      href: "/onboarding/developer",
      title: "Tell us about you",
      description: "Used to contact you about your integration.",
      fields: [
        {
          name: "phone",
          label: "Phone number",
          type: "tel",
          min: 7,
          max: 20,
          autoComplete: "tel",
          hint: "Ugandan numbers are formatted as +256 772 418 093.",
        },
        {
          name: "country_code",
          label: "Country",
          type: "select",
          min: 2,
          max: 2,
          options: countryOptions,
        },
        {
          name: "use_case",
          label: "What will you build?",
          type: "textarea",
          min: 1,
          max: 500,
          hint: "For example: collect subscription payments in our school management app.",
        },
      ],
    },
    {
      key: "organization",
      label: "Organisation",
      href: "/onboarding/organization",
      title: "Your organisation",
      description: "Projects, keys and team members belong to an organisation.",
      fields: [
        {
          name: "organization_name",
          label: "Organisation or company name",
          type: "text",
          min: 2,
          max: 160,
          autoComplete: "organization",
        },
        {
          name: "project_name",
          label: "First project name",
          type: "text",
          min: 2,
          max: 120,
          hint: "One project per product, e.g. “Mezora” or “AkiliBiz”. You can add more later.",
        },
      ],
    },
    verificationStep,
    reviewStep,
  ],
  business: [
    {
      key: "profile",
      label: "Business",
      href: "/onboarding/business",
      title: "About your business",
      description: "Basic details about the business that will receive payments.",
      fields: [
        {
          name: "business_name",
          label: "Business name",
          type: "text",
          min: 2,
          max: 160,
          autoComplete: "organization",
        },
        {
          name: "registration_type",
          label: "Registration type",
          type: "select",
          min: 1,
          max: 40,
          options: registrationTypes,
        },
        {
          name: "category",
          label: "Business category",
          type: "select",
          min: 1,
          max: 80,
          options: categories,
        },
        {
          name: "country_code",
          label: "Country",
          type: "select",
          min: 2,
          max: 2,
          options: countryOptions,
        },
      ],
    },
    {
      key: "organization",
      label: "Contact",
      href: "/onboarding/organization",
      title: "Contact and representative",
      description: "How customers and Kivanta can reach the business.",
      fields: [
        {
          name: "business_email",
          label: "Business email",
          type: "email",
          min: 3,
          max: 254,
          autoComplete: "email",
        },
        {
          name: "business_phone",
          label: "Business phone number",
          type: "tel",
          min: 7,
          max: 20,
          autoComplete: "tel",
        },
        {
          name: "address",
          label: "Business address",
          type: "textarea",
          min: 3,
          max: 300,
          autoComplete: "street-address",
        },
        {
          name: "representative_name",
          label: "Authorized representative",
          type: "text",
          min: 2,
          max: 200,
          hint: "The person legally able to act for the business.",
        },
      ],
    },
    verificationStep,
    reviewStep,
  ],
};

export function stepFor(type: AccountType, key: string | undefined): StepDef {
  const list = steps[type];
  return list.find((s) => s.key === key) ?? list[0]!;
}

export function nextStep(type: AccountType, key: StepKey): StepDef | undefined {
  const list = steps[type];
  return list[list.findIndex((s) => s.key === key) + 1];
}

/** Builds a zod schema from field definitions (UX validation; the API re-validates). */
export function schemaFor(fields: FieldDef[]) {
  const shape: Record<string, z.ZodType<string>> = {};
  for (const f of fields) {
    let s = z.string().trim();
    s = f.min <= 1 ? s.min(1, "Required") : s.min(f.min, `Must be at least ${f.min} characters`);
    s = s.max(f.max, `Must be at most ${f.max} characters`);
    if (f.type === "email")
      s = s.pipe(z.email("Enter a valid email address")) as unknown as z.ZodString;
    shape[f.name] = s;
  }
  return z.object(shape);
}

/** Maps an API validation path (`data.phone`) to the step that owns the field. */
export function stepForField(type: AccountType, apiField: string): StepDef | undefined {
  const name = apiField.replace(/^data\./, "");
  return steps[type].find((s) => s.fields.some((f) => f.name === name));
}
