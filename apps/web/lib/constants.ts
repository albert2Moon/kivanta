/** HttpOnly cookie holding the opaque session token. Never readable by client JS. */
export const SESSION_COOKIE = "kv_session";
/** Two-factor sign-in challenge (password checked, code still needed). HttpOnly, 5 minutes. */
export const MFA_COOKIE = "kv_mfa";
/** Non-sensitive UI preference: which organization the dashboard shows. The API
 * re-authorizes membership on every request, so tampering grants nothing. */
export const ACTIVE_ORG_COOKIE = "kv_org";
