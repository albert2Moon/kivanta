/** Public (browser-visible) configuration. Never put secrets here. */
export const publicEnv = {
  apiDocsUrl: process.env.NEXT_PUBLIC_API_DOCS_URL ?? "http://localhost:4000/docs",
};
