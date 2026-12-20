/** Public (browser-visible) configuration. Never put secrets here. */
export const publicEnv = {
  apiDocsUrl: process.env.NEXT_PUBLIC_API_DOCS_URL ?? "http://localhost:4000/docs",
  /** Home page "Made for businesses like yours": off until real photography exists. */
  showAudienceSection: process.env.NEXT_PUBLIC_SHOW_AUDIENCE_SECTION === "true",
};
