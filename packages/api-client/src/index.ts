/**
 * Typed client for the Kivanta API, generated from the Rust API's OpenAPI spec.
 *
 * Regenerate with `pnpm openapi:generate` after changing any API route or schema.
 * CI fails if the committed spec is out of date.
 */
import createClient, { type ClientOptions } from "openapi-fetch";

import type { components, paths } from "./schema";

export type { components, paths };
export type Schemas = components["schemas"];

export type ApiErrorBody = Schemas["ErrorBody"];
export type User = Schemas["User"];
export type Organization = Schemas["Organization"];
export type Project = Schemas["Project"];
export type ApiKey = Schemas["ApiKey"];
export type CreatedApiKey = Schemas["CreatedApiKey"];
export type MeResponse = Schemas["MeResponse"];
export type SessionSummary = Schemas["SessionSummary"];
export type NotificationPreference = Schemas["NotificationPreference"];
export type DataExport = Schemas["DataExport"];
export type NotificationCategory = Schemas["NotificationCategory"];
export type Refund = Schemas["Refund"];
export type EmailChange = Schemas["EmailChange"];
export type OrganizationRefund = Schemas["OrganizationRefund"];
export type MfaStatus = Schemas["MfaStatus"];
export type MembershipSummary = Schemas["MembershipSummary"];
export type OnboardingRecord = Schemas["OnboardingRecord"];
export type Member = Schemas["Member"];
export type AuditLogEntry = Schemas["AuditLogEntry"];
export type Invitation = Schemas["Invitation"];
export type InvitationPreview = Schemas["InvitationPreview"];
export type AssignableRole = Schemas["AssignableRole"];
export type Verification = Schemas["Verification"];
export type DocumentRequirement = Schemas["DocumentRequirement"];
export type VerificationQueueItem = Schemas["VerificationQueueItem"];
export type VerificationReview = Schemas["VerificationReview"];
export type Branch = Schemas["Branch"];
export type BranchStatus = Schemas["BranchStatus"];
export type UpdateProfileInput = Schemas["UpdateProfileInput"];

export function createKivantaClient(options: ClientOptions) {
  return createClient<paths>(options);
}

export type KivantaClient = ReturnType<typeof createKivantaClient>;

/** Thrown for non-2xx responses so callers (and TanStack Query) can handle them uniformly. */
export class ApiRequestError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly details: { field: string; message: string }[] = [],
    /** Set for `plan_limit_reached`: which limit, and the plan that allows more. */
    readonly planLimit: Schemas["PlanLimitError"] | null = null,
  ) {
    super(message);
    this.name = "ApiRequestError";
  }

  static from(status: number, body: unknown): ApiRequestError {
    const error = (body as Partial<ApiErrorBody> | undefined)?.error;
    return new ApiRequestError(
      status,
      error?.code ?? "unknown_error",
      error?.message ?? `Request failed with status ${status}`,
      error?.details ?? [],
      error?.plan_limit ?? null,
    );
  }
}

/** Unwraps `{ data }` or throws {@link ApiRequestError}. */
/**
 * The `data` of a successful response, or throws an `ApiRequestError`. A
 * success with no body (204 No Content) returns `undefined`.
 */
export function unwrap<T>(result: { data?: { data: T }; error?: unknown; response: Response }): T {
  if (result.data !== undefined) return result.data.data;
  if (result.response.ok && result.error === undefined) return undefined as T;
  throw ApiRequestError.from(result.response.status, result.error);
}
export type Payment = Schemas["Payment"];
export type PaymentDetail = Schemas["PaymentDetail"];
export type WebhookEndpoint = Schemas["WebhookEndpoint"];
export type CreatedEndpoint = Schemas["CreatedEndpoint"];
export type RotatedSecret = Schemas["RotatedSecret"];
export type WebhookDelivery = Schemas["Delivery"];
export type PaymentLink = Schemas["PaymentLink"];
export type PaymentSummary = Schemas["PaymentSummary"];
export type PublicLink = Schemas["PublicLink"];
export type PublicPayment = Schemas["PublicPayment"];
export type Invoice = Schemas["Invoice"];
export type Message = Schemas["Message"];
export type MessageDetail = Schemas["MessageDetail"];
export type MessageTemplate = Schemas["MessageTemplate"];
export type ControlMessageTemplate = Schemas["ControlMessageTemplate"];
export type InvoiceReminder = Schemas["InvoiceReminder"];
export type ProjectCredits = Schemas["ProjectCredits"];
export type MessagePreview = Schemas["MessagePreview"];
export type TemplateLibrary = Schemas["TemplateLibrary"];
export type CreditBundle = Schemas["Bundle"];
export type CreditPurchase = Schemas["CreditPurchase"];
export type CreditTransaction = Schemas["CreditTransaction"];
export type DailyReport = Schemas["DailyReport"];
