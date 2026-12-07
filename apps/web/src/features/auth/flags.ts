/**
 * Sign-in is off unless the build sets `VITE_LOGIN_ENABLED=1` (spec 004, T054): demo and test
 * builds run as a local owner. Builds served by the real server turn it on. The server enforces
 * authentication either way (FR-004).
 */
export const LOGIN_ENABLED = import.meta.env["VITE_LOGIN_ENABLED"] === "1";

/** Organization SSO stays off until the backend serves `/auth/oidc/*`. */
export const SSO_LOGIN_ENABLED = false;
