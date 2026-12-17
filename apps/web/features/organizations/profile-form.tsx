"use client";

import {
  ApiRequestError,
  type Organization,
  type UpdateProfileInput,
  unwrap,
} from "@kivanta/api-client";
import { Lock } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { OptionSelect } from "@/components/kivanta/option-select";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Field,
  FieldDescription,
  FieldError,
  FieldGroup,
  FieldLegend,
  FieldSet,
  FieldLabel,
} from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { Textarea } from "@/components/ui/textarea";
import { categories, registrationTypes } from "@/features/onboarding/steps";
import { browserApi } from "@/lib/api/browser";
import { countries } from "@/lib/countries";

type Values = Record<
  | "name"
  | "country_code"
  | "registration_type"
  | "category"
  | "business_email"
  | "business_phone"
  | "address"
  | "representative_name"
  | "use_case",
  string
>;

const countryOptions = countries.map((c) => ({ value: c.code, label: c.name }));

function initialValues(org: Organization): Values {
  const p = (org.profile ?? {}) as Record<string, unknown>;
  const s = (k: string) => (typeof p[k] === "string" ? (p[k] as string) : "");
  return {
    name: org.name,
    country_code: org.country_code,
    registration_type: s("registration_type"),
    category: s("category"),
    business_email: s("business_email"),
    business_phone: s("business_phone"),
    address: s("address"),
    representative_name: s("representative_name"),
    use_case: s("use_case"),
  };
}

/**
 * Edits the organisation profile. Only changed fields are sent; the API decides
 * what may change (legal details lock once verification is submitted).
 */
export function ProfileForm({ organization }: { organization: Organization }) {
  const router = useRouter();
  const isBusiness = organization.kind === "business";
  const legalLocked =
    organization.verification_status === "pending" ||
    organization.verification_status === "verified";
  const [saved, setSaved] = useState(() => initialValues(organization));
  const [values, setValues] = useState(saved);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [formError, setFormError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);

  const changed = (Object.keys(values) as (keyof Values)[]).filter(
    (k) => values[k].trim() !== saved[k].trim(),
  );
  const set = (k: keyof Values) => (v: string) => setValues((prev) => ({ ...prev, [k]: v }));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrors({});
    setFormError(null);
    const body: Record<string, string> = {};
    for (const k of changed) body[k] = values[k].trim();
    setPending(true);
    try {
      unwrap(
        await browserApi.PATCH("/v1/organizations/{organization_id}", {
          params: { path: { organization_id: organization.id } },
          body: body as UpdateProfileInput,
        }),
      );
      setSaved(values);
      toast.success("Profile saved");
      router.refresh();
    } catch (err) {
      if (err instanceof ApiRequestError && err.details.length) {
        setErrors(Object.fromEntries(err.details.map((d) => [d.field, d.message])));
        setFormError("Check the highlighted fields.");
      } else {
        setFormError(err instanceof Error ? err.message : "The profile couldn't be saved.");
      }
    } finally {
      setPending(false);
    }
  };

  const text = (
    k: keyof Values,
    label: string,
    props: React.ComponentProps<typeof Input> = {},
    description?: string,
  ) => (
    <Field data-invalid={errors[k] ? true : undefined} data-disabled={props.disabled || undefined}>
      <FieldLabel htmlFor={`profile-${k}`}>{label}</FieldLabel>
      <Input
        id={`profile-${k}`}
        value={values[k]}
        onChange={(e) => set(k)(e.target.value)}
        aria-invalid={errors[k] ? true : undefined}
        {...props}
      />
      {description ? <FieldDescription>{description}</FieldDescription> : null}
      {errors[k] ? <FieldError>{sentence(errors[k])}</FieldError> : null}
    </Field>
  );

  const select = (
    k: keyof Values,
    label: string,
    options: readonly { value: string; label: string }[],
    disabled = false,
  ) => (
    <Field data-invalid={errors[k] ? true : undefined} data-disabled={disabled || undefined}>
      <FieldLabel htmlFor={`profile-${k}`}>{label}</FieldLabel>
      {disabled ? (
        <Input
          id={`profile-${k}`}
          value={options.find((o) => o.value === values[k])?.label ?? values[k]}
          disabled
          readOnly
        />
      ) : (
        <OptionSelect
          id={`profile-${k}`}
          value={values[k]}
          onValueChange={set(k)}
          options={options}
          invalid={Boolean(errors[k])}
        />
      )}
      {errors[k] ? <FieldError>{sentence(errors[k])}</FieldError> : null}
    </Field>
  );

  return (
    <form onSubmit={submit} noValidate className="grid gap-8">
      {formError ? (
        <Alert variant="destructive">
          <AlertDescription>{formError}</AlertDescription>
        </Alert>
      ) : null}
      <FieldSet>
        <FieldLegend>Legal details</FieldLegend>
        {legalLocked ? (
          <FieldDescription className="flex items-start gap-2">
            <Lock className="mt-0.5 size-4 shrink-0" aria-hidden />
            {organization.verification_status === "pending"
              ? "These are being verified, so they can't change right now."
              : "These were verified, so they can't be changed here."}{" "}
            Contact Kivanta support if they need correcting.
          </FieldDescription>
        ) : (
          <FieldDescription>
            {isBusiness
              ? "Use the details on your registration documents. They lock once you submit them for verification."
              : "They lock once you submit them for verification."}
          </FieldDescription>
        )}
        <FieldGroup className="grid gap-6 md:grid-cols-2">
          <div className="md:col-span-2">
            {text("name", isBusiness ? "Business name" : "Organisation name", {
              disabled: legalLocked,
              autoComplete: "organization",
            })}
          </div>
          {isBusiness
            ? select("registration_type", "Registration type", registrationTypes, legalLocked)
            : null}
          {select("country_code", "Country", countryOptions, legalLocked)}
        </FieldGroup>
      </FieldSet>
      <FieldSet>
        <FieldLegend>{isBusiness ? "Contact details" : "About"}</FieldLegend>
        <FieldDescription>You can update these at any time.</FieldDescription>
        {isBusiness ? (
          <FieldGroup className="grid gap-6 md:grid-cols-2">
            {select("category", "Category", categories)}
            {text("representative_name", "Authorised representative", {
              autoComplete: "name",
            })}
            {text("business_email", "Business email", { type: "email", autoComplete: "email" })}
            {text("business_phone", "Business phone", { type: "tel", autoComplete: "tel" })}
            <div className="md:col-span-2">
              <Field data-invalid={errors.address ? true : undefined}>
                <FieldLabel htmlFor="profile-address">Address</FieldLabel>
                <Textarea
                  id="profile-address"
                  rows={2}
                  value={values.address}
                  onChange={(e) => set("address")(e.target.value)}
                  aria-invalid={errors.address ? true : undefined}
                />
                {errors.address ? <FieldError>{sentence(errors.address)}</FieldError> : null}
              </Field>
            </div>
          </FieldGroup>
        ) : (
          <FieldGroup>{text("use_case", "What you're building")}</FieldGroup>
        )}
      </FieldSet>
      <div className="flex flex-wrap items-center justify-end gap-3">
        {changed.length ? (
          <span className="text-caption text-muted-foreground">Unsaved changes</span>
        ) : null}
        <Button
          type="button"
          variant="outline"
          disabled={!changed.length || pending}
          onClick={() => {
            setValues(saved);
            setErrors({});
            setFormError(null);
          }}
        >
          Discard
        </Button>
        <Button type="submit" disabled={!changed.length || pending}>
          {pending ? <Spinner data-icon="inline-start" /> : null}
          Save changes
        </Button>
      </div>
    </form>
  );
}

function sentence(message: string) {
  return message.charAt(0).toUpperCase() + message.slice(1) + (message.endsWith(".") ? "" : ".");
}
