import "server-only";

import { z } from "zod";

const schema = z.object({
  KIVANTA_API_URL: z.url().default("http://localhost:4000"),
  NODE_ENV: z.enum(["development", "test", "production"]).default("development"),
});

/** Validated server-side environment. Import only from server code. */
export const env = schema.parse({
  KIVANTA_API_URL: process.env.KIVANTA_API_URL,
  NODE_ENV: process.env.NODE_ENV,
});

export const isProduction = env.NODE_ENV === "production";
