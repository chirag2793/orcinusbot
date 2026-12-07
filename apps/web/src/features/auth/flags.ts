/**
 * Sign-in is switched off during testing (spec 004, T054): the UI runs as a local owner and shows
 * no login page. The server still enforces authentication (FR-004).
 */
export const LOGIN_ENABLED = false;

/** Organization SSO stays off until the backend serves `/auth/oidc/*`. */
export const SSO_LOGIN_ENABLED = false;
