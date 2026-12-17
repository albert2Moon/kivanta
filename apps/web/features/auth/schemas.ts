import { z } from "zod";

// Client-side checks mirror the API's rules for fast feedback only; the API is
// the authority and re-validates everything.
export const loginSchema = z.object({
  email: z.email("Enter a valid email address"),
  password: z.string().min(1, "Enter your password"),
});

export const registerSchema = z
  .object({
    full_name: z.string().trim().min(1, "Enter your name").max(200),
    email: z.email("Enter a valid email address"),
    password: z.string().min(12, "Use at least 12 characters").max(128),
    confirm_password: z.string(),
  })
  .refine((v) => v.password === v.confirm_password, {
    path: ["confirm_password"],
    message: "Passwords do not match",
  });

export const emailOnlySchema = z.object({ email: z.email("Enter a valid email address") });

export const resetPasswordSchema = z
  .object({
    password: z.string().min(12, "Use at least 12 characters").max(128),
    confirm_password: z.string(),
  })
  .refine((v) => v.password === v.confirm_password, {
    path: ["confirm_password"],
    message: "Passwords do not match",
  });

export const otpSchema = z.object({ code: z.string().regex(/^\d{6}$/, "Enter the 6-digit code") });

export type LoginValues = z.infer<typeof loginSchema>;
export type RegisterValues = z.infer<typeof registerSchema>;
