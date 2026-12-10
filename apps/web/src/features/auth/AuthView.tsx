import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import { ApiError } from "../../api/client";
import { Badge, Banner, Button, Card } from "../../components/ui";
import { formatExplicitTimestamp } from "../../i18n";
import { useUgglaApp } from "../../state/sessionStore";
import { SSO_LOGIN_ENABLED } from "./flags";
import { ChangePasswordForm } from "./ChangePasswordView";
import { SignInPage } from "./SignInPage";

export interface RoleGateProps {
  readonly allowedRoles: readonly string[];
  readonly actionLabel?: string;
  readonly children: React.ReactNode;
  readonly fallback?: React.ReactNode;
}

export function RoleGate({
  allowedRoles,
  actionLabel,
  children,
  fallback,
}: RoleGateProps): React.ReactElement {
  const intl = useIntl();
  const { hasRole, session } = useUgglaApp();

  if (hasRole(allowedRoles)) {
    return <>{children}</>;
  }

  if (fallback !== undefined) {
    return <>{fallback}</>;
  }

  const activeRole =
    session?.authenticated && session.roles.length > 0
      ? session.roles.join(", ")
      : intl.formatMessage({ id: "auth.guestRole", defaultMessage: "guest" });

  return (
    <Banner
      variant="info"
      role="status"
      title={intl.formatMessage({ id: "auth.insufficientRole" }, { role: activeRole })}
    >
      {actionLabel ? (
        <p>
          <FormattedMessage
            id="auth.restrictedActionDetail"
            defaultMessage="Restricted action ({actionLabel}). Required roles: {requiredRoles}."
            values={{
              actionLabel,
              requiredRoles: allowedRoles.join(", "),
            }}
          />
        </p>
      ) : null}
    </Banner>
  );
}

function validateSafeRedirectUrl(rawUrl: string): string | null {
  try {
    const base = typeof window !== "undefined" ? window.location.origin : "https://localhost";
    const parsed = new URL(rawUrl, base);
    if (parsed.protocol !== "https:" && parsed.protocol !== "http:") {
      return null;
    }
    return parsed.toString();
  } catch {
    return null;
  }
}

function formatAuthError(err: unknown, fallbackMessage: string): string {
  if (err instanceof ApiError) {
    return err.message;
  }
  if (err instanceof Error && err.message.trim().length > 0) {
    return err.message;
  }
  return fallbackMessage;
}

export interface AuthViewProps {
  readonly onOidcRedirect?: (authorizationUrl: string) => void;
  /** Overrides the build default, so the disabled flow stays tested. */
  readonly ssoEnabled?: boolean;
}

export function AuthView({
  onOidcRedirect,
  ssoEnabled = SSO_LOGIN_ENABLED,
}: AuthViewProps = {}): React.ReactElement {
  const intl = useIntl();
  const { api, session, sessionLoading, sessionExpired, signOut, timeZone } = useUgglaApp();

  const [authError, setAuthError] = React.useState<string | null>(null);
  const [isStartingOidc, setIsStartingOidc] = React.useState(false);
  const [isSigningOut, setIsSigningOut] = React.useState(false);

  const handleOidcStart = async (): Promise<void> => {
    setAuthError(null);
    setIsStartingOidc(true);
    try {
      const resp = await api.startOidc({});
      const safeUrl = validateSafeRedirectUrl(resp.authorization_url);
      if (safeUrl === null) {
        setAuthError(
          intl.formatMessage({
            id: "auth.invalidOidcUrl",
            defaultMessage: "Identity provider returned an unsafe authorization URL.",
          }),
        );
        return;
      }
      if (onOidcRedirect) {
        onOidcRedirect(safeUrl);
      } else if (typeof window !== "undefined") {
        window.location.assign(safeUrl);
      }
    } catch (err) {
      setAuthError(formatAuthError(err, intl.formatMessage({ id: "error.genericDescription" })));
    } finally {
      setIsStartingOidc(false);
    }
  };

  const handleSignOut = async (): Promise<void> => {
    setAuthError(null);
    setIsSigningOut(true);
    try {
      await signOut();
    } catch (err) {
      setAuthError(formatAuthError(err, intl.formatMessage({ id: "error.genericDescription" })));
    } finally {
      setIsSigningOut(false);
    }
  };

  const formattedExpiry = React.useMemo(() => {
    if (!session?.expires_at) {
      return null;
    }
    try {
      return formatExplicitTimestamp(session.expires_at, timeZone);
    } catch {
      return session.expires_at;
    }
  }, [session?.expires_at, timeZone]);

  if (!session?.authenticated) {
    return (
      <SignInPage
        outsideError={authError}
        sso={
          ssoEnabled ? (
            <Button
              variant="secondary"
              disabled={isStartingOidc}
              onClick={() => {
                void handleOidcStart();
              }}
            >
              {isStartingOidc ? (
                <FormattedMessage id="auth.signingIn" />
              ) : (
                <FormattedMessage id="auth.signInHostedOidc" />
              )}
            </Button>
          ) : undefined
        }
      />
    );
  }

  return (
    <div className="stack">
      <header className="stack">
        <h1>
          <FormattedMessage id="auth.signInTitle" />
        </h1>
      </header>

      {sessionExpired ? (
        <Banner
          variant="warning"
          role="alert"
          data-testid="session-expired-banner"
          title={<FormattedMessage id="auth.sessionExpired" />}
        />
      ) : null}

      {authError ? <Banner variant="danger" role="alert" title={authError} /> : null}

      {sessionLoading ? (
        <Banner variant="info" role="status">
          <FormattedMessage id="common.loading" />
        </Banner>
      ) : null}

      <div className="stack">
        <Card
          title={
            session.display_name ??
            session.subject_id ??
            intl.formatMessage({
              id: "auth.activeSessionTitle",
              defaultMessage: "Active session",
            })
          }
          description={
            <FormattedMessage
              id="auth.organizationLabel"
              values={{
                organization:
                  session.org_id ??
                  intl.formatMessage({
                    id: "auth.personalOrg",
                    defaultMessage: "Personal workspace",
                  }),
              }}
            />
          }
          headerActions={
            <Button
              variant="secondary"
              data-testid="sign-out-button"
              disabled={isSigningOut}
              onClick={() => {
                void handleSignOut();
              }}
            >
              <FormattedMessage id="auth.signOut" />
            </Button>
          }
        >
          <div className="stack">
            {session.device_bound ? (
              <Banner
                variant="info"
                role="status"
                title={<FormattedMessage id="auth.deviceBoundSession" />}
              >
                <p>
                  <FormattedMessage
                    id="auth.deviceIdLabel"
                    values={{
                      deviceId:
                        session.device_id ??
                        intl.formatMessage({
                          id: "auth.unknownDevice",
                          defaultMessage: "unknown",
                        }),
                    }}
                  />
                </p>
              </Banner>
            ) : (
              <Banner
                variant="warning"
                role="status"
                title={intl.formatMessage({
                  id: "auth.sessionNotDeviceBound",
                  defaultMessage: "Session is not bound to a verified device.",
                })}
              />
            )}

            <div
              className="cluster"
              aria-label={intl.formatMessage({
                id: "auth.rolesHeading",
                defaultMessage: "Assigned roles",
              })}
            >
              {session.roles.length > 0 ? (
                session.roles.map((role) => (
                  <Badge key={role} variant="info">
                    <FormattedMessage id="auth.roleLabel" values={{ role }} />
                  </Badge>
                ))
              ) : (
                <Badge variant="neutral">
                  <FormattedMessage id="auth.roleLabel" values={{ role: "viewer" }} />
                </Badge>
              )}
            </div>

            {formattedExpiry ? (
              <p data-testid="session-expiry">
                <FormattedMessage
                  id="auth.sessionExpiresAt"
                  defaultMessage="Session expires at {timestamp}"
                  values={{ timestamp: formattedExpiry }}
                />
              </p>
            ) : null}
          </div>
        </Card>

        {session.password_sign_in === true ? (
          <Card
            title={intl.formatMessage({
              id: "auth.changePasswordCard",
              defaultMessage: "Change password",
            })}
            description={intl.formatMessage({
              id: "auth.changePasswordCardBody",
              defaultMessage:
                "Signed in with your username and password? Choose a new password here. Other browsers are signed out.",
            })}
          >
            <ChangePasswordForm />
          </Card>
        ) : null}

        <Card
          title={intl.formatMessage({
            id: "auth.roleAccessTitle",
            defaultMessage: "Role-gated capabilities",
          })}
          description={intl.formatMessage({
            id: "auth.roleAccessDescription",
            defaultMessage:
              "Administrative and execution actions are gated by your organization role and enforced server-side.",
          })}
        >
          <div className="stack">
            <RoleGate
              allowedRoles={["owner", "admin"]}
              actionLabel={intl.formatMessage({
                id: "auth.adminActionsLabel",
                defaultMessage: "manage Vault grants, organization policies, and connectors",
              })}
            >
              <Banner
                variant="info"
                role="status"
                title={intl.formatMessage({
                  id: "auth.adminActionsPermitted",
                  defaultMessage:
                    "Administrative permissions active (owner/admin): Vault grants, connectors, and budgets enabled.",
                })}
              />
            </RoleGate>

            <RoleGate
              allowedRoles={["owner", "admin", "operator"]}
              actionLabel={intl.formatMessage({
                id: "auth.operatorActionsLabel",
                defaultMessage: "run bots, take interactive live control, and decide approvals",
              })}
            >
              <Banner
                variant="info"
                role="status"
                title={intl.formatMessage({
                  id: "auth.operatorActionsPermitted",
                  defaultMessage:
                    "Operator permissions active: chat runs, live-view leases, and approvals enabled.",
                })}
              />
            </RoleGate>
          </div>
        </Card>
      </div>
    </div>
  );
}
