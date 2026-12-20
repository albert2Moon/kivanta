"use client";

import { CheckCircle2 } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/browser";
import { cn } from "@/lib/utils";

const topics = [
  ["getting_started", "Getting started with Kivanta"],
  ["pricing", "Pricing and plans"],
  ["developers", "Developers and the API"],
  ["partnerships", "Partnerships"],
  ["support", "Help with my account"],
  ["other", "Something else"],
] as const;

type Topic = (typeof topics)[number][0];
type Errors = Partial<Record<"name" | "email" | "phone" | "business" | "message" | "form", string>>;

/** Messages from the API's field names to sentences people read. */
const fieldMessages: Record<string, string> = {
  name: "Enter your name.",
  email: "Enter a valid email address, like name@example.com.",
  phone: "Enter a phone number, like 0772 418 093.",
  business: "Keep the business name under 120 characters.",
  message: "Write at least 10 characters so we can help.",
};

export function ContactForm({ supportEmail }: { supportEmail: string }) {
  const [state, setState] = useState<"idle" | "sending" | "sent">("idle");
  const [errors, setErrors] = useState<Errors>({});
  const [topic, setTopic] = useState<Topic>("getting_started");

  async function onSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const value = (k: string) => String(form.get(k) ?? "").trim();
    const input = {
      name: value("name"),
      email: value("email"),
      phone: value("phone") || null,
      business: value("business") || null,
      topic,
      message: value("message"),
      website: value("website") || null,
    };

    // Check the obvious mistakes here; the API checks everything again.
    const found: Errors = {};
    if (!input.name) found.name = fieldMessages.name;
    if (!/^\S+@\S+\.\S+$/.test(input.email)) found.email = fieldMessages.email;
    if (input.message.length < 10) found.message = fieldMessages.message;
    setErrors(found);
    if (Object.keys(found).length > 0) {
      focusFirst(Object.keys(found)[0]);
      return;
    }

    setState("sending");
    try {
      const { error, response } = await browserApi.POST("/v1/public/contact", { body: input });
      if (!error) {
        setState("sent");
        return;
      }
      const fromApi: Errors = {};
      for (const d of (error.error.details as { field: string }[] | null | undefined) ?? []) {
        if (d.field in fieldMessages) fromApi[d.field as keyof Errors] = fieldMessages[d.field];
      }
      if (Object.keys(fromApi).length === 0) {
        fromApi.form =
          response.status === 429
            ? "You've sent several messages in a short time. Please wait a little and try again."
            : `We couldn't send your message. Please try again, or email ${supportEmail}.`;
      }
      setErrors(fromApi);
      focusFirst(Object.keys(fromApi)[0]);
    } catch {
      setErrors({
        form: `We couldn't reach Kivanta. Check your connection and try again, or email ${supportEmail}.`,
      });
    }
    setState("idle");
  }

  if (state === "sent") {
    return (
      <div role="status" className="rounded-xl border border-border bg-card p-6">
        <CheckCircle2 aria-hidden className="size-6 text-success" />
        <h2 className="mt-3 text-heading">Message sent</h2>
        <p className="mt-2 text-body text-muted-foreground">
          Thanks for getting in touch. Someone on the team will reply by email.
        </p>
      </div>
    );
  }

  return (
    <form
      noValidate
      onSubmit={onSubmit}
      className="grid gap-5 rounded-xl border border-border bg-card p-6"
    >
      <div className="grid gap-5 sm:grid-cols-2">
        <TextField name="name" label="Your name" autoComplete="name" required error={errors.name} />
        <TextField
          name="email"
          label="Email"
          type="email"
          autoComplete="email"
          required
          error={errors.email}
        />
        <TextField
          name="phone"
          label="Phone or WhatsApp"
          type="tel"
          autoComplete="tel"
          optional
          error={errors.phone}
        />
        <TextField
          name="business"
          label="Business or app name"
          autoComplete="organization"
          optional
          error={errors.business}
        />
      </div>
      <div className="grid gap-2">
        <Label htmlFor="contact-topic">What is it about?</Label>
        <Select
          items={topics.map(([value, label]) => ({ value, label }))}
          value={topic}
          onValueChange={(v) => v && setTopic(v as Topic)}
        >
          <SelectTrigger id="contact-topic" className="w-full text-body data-[size=default]:h-11">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {topics.map(([value, label]) => (
              <SelectItem key={value} value={value}>
                {label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      <div className="grid gap-2">
        <Label htmlFor="contact-message">Message</Label>
        <Textarea
          id="contact-message"
          name="message"
          rows={6}
          maxLength={4000}
          required
          aria-invalid={errors.message ? true : undefined}
          aria-describedby={errors.message ? "contact-message-error" : undefined}
        />
        <FieldMessage id="contact-message-error" message={errors.message} />
      </div>
      {/* Hidden from people; bots that fill it are ignored. */}
      <div aria-hidden className="absolute -left-[9999px] h-0 w-0 overflow-hidden">
        <label>
          Website
          <input name="website" tabIndex={-1} autoComplete="off" />
        </label>
      </div>
      {errors.form ? (
        <p role="alert" className="text-ui text-destructive">
          {errors.form}
        </p>
      ) : null}
      <div className="flex flex-wrap items-center gap-4">
        <Button type="submit" className="h-11 px-5" disabled={state === "sending"}>
          {state === "sending" ? "Sending…" : "Send message"}
        </Button>
        <p className="text-caption text-muted-foreground">We reply by email.</p>
      </div>
    </form>
  );
}

function focusFirst(field: string | undefined) {
  if (!field || field === "form") return;
  document.getElementById(`contact-${field}`)?.focus();
}

function TextField({
  name,
  label,
  optional,
  error,
  ...props
}: {
  name: string;
  label: string;
  optional?: boolean;
  error?: string;
} & React.ComponentProps<typeof Input>) {
  const id = `contact-${name}`;
  return (
    <div className="grid gap-2">
      <Label htmlFor={id}>
        {label}
        {optional ? <span className="font-normal text-muted-foreground"> (optional)</span> : null}
      </Label>
      <Input
        id={id}
        name={name}
        className={cn("h-11")}
        aria-invalid={error ? true : undefined}
        aria-describedby={error ? `${id}-error` : undefined}
        {...props}
      />
      <FieldMessage id={`${id}-error`} message={error} />
    </div>
  );
}

function FieldMessage({ id, message }: { id: string; message?: string }) {
  return message ? (
    <p id={id} className="text-caption text-destructive">
      {message}
    </p>
  ) : null;
}
