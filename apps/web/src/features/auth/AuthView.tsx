import * as React from "react";
import { ArrowRight, Eye, EyeOff, Monitor, ShieldCheck, Users } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { ApiError } from "../../api/client";
import { Badge, Banner, Button, Card, Input } from "../../components/ui";
import { BrandMark } from "../../components/BrandMark";
import { Constellation, useFitSize } from "../../components/Constellation";
import { formatExplicitTimestamp } from "../../i18n";
import { useUgglaApp } from "../../state/sessionStore";
import { SSO_LOGIN_ENABLED } from "./flags";
import { CapsLockHint, LoginDemo, ServerStatus, useCapsLock } from "./LoginExtras";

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
  const {
    api,
    session,
    sessionLoading,
    sessionExpired,
    setSession,
    refreshPolicyLock,
    signOut,
    timeZone,
  } = useUgglaApp();

  const [localToken, setLocalToken] = React.useState("");
  const [tokenError, setTokenError] = React.useState<string | null>(null);
  const [authError, setAuthError] = React.useState<string | null>(null);
  const [isStartingOidc, setIsStartingOidc] = React.useState(false);
  const [isLoggingIn, setIsLoggingIn] = React.useState(false);
  const [isSigningOut, setIsSigningOut] = React.useState(false);
  const [showToken, setShowToken] = React.useState(false);
  const [useToken, setUseToken] = React.useState(false);
  const [username, setUsername] = React.useState("");
  const [password, setPassword] = React.useState("");
  const [showPassword, setShowPassword] = React.useState(false);
  const { capsLock, onKey } = useCapsLock();
  const passwordMode = session?.password_sign_in === true && !useToken;
  const signedIn = session?.authenticated === true;

  // Put the cursor in the first field, so typing can start at once.
  React.useEffect(() => {
    if (signedIn) {
      return;
    }
    const first = document.getElementById(passwordMode ? "login-username" : "local-install-token");
    if (first instanceof HTMLInputElement && document.activeElement === document.body) {
      first.focus();
    }
  }, [passwordMode, signedIn]);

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

  const handleLocalLogin = async (event: React.SyntheticEvent<HTMLFormElement>): Promise<void> => {
    event.preventDefault();
    setAuthError(null);

    const trimmed = localToken.trim();
    if (trimmed.length === 0) {
      setTokenError(
        intl.formatMessage({
          id: "auth.tokenRequired",
          defaultMessage: "Install token is required.",
        }),
      );
      return;
    }

    setTokenError(null);
    setIsLoggingIn(true);
    try {
      const nextSession = await api.localLogin({ token: trimmed });
      setLocalToken("");
      setSession(nextSession);
      if (nextSession.authenticated) {
        void refreshPolicyLock();
      }
    } catch (err) {
      setAuthError(formatAuthError(err, intl.formatMessage({ id: "error.genericDescription" })));
    } finally {
      setIsLoggingIn(false);
    }
  };

  const handlePasswordLogin = async (
    event: React.SyntheticEvent<HTMLFormElement>,
  ): Promise<void> => {
    event.preventDefault();
    setAuthError(null);
    if (username.trim().length === 0 || password.length === 0) {
      setAuthError(
        intl.formatMessage({
          id: "auth.passwordRequired",
          defaultMessage: "Enter your username and password.",
        }),
      );
      return;
    }
    setIsLoggingIn(true);
    try {
      const nextSession = await api.passwordLogin({ username: username.trim(), password });
      setPassword("");
      setSession(nextSession);
      if (nextSession.authenticated && nextSession.password_change_required !== true) {
        void refreshPolicyLock();
      }
    } catch (err) {
      setAuthError(formatAuthError(err, intl.formatMessage({ id: "error.genericDescription" })));
    } finally {
      setIsLoggingIn(false);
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

  // The core fills the space between the words and the form, within the window.
  const coreSize = useFitSize(220, 440, 300, 0.3);

  if (!session?.authenticated) {
    return (
      <div className="login">
        <section className="login__copy">
          <p className="login__eyebrow">
            <span className="login__eyebrow-name">Uggla</span>
            <span aria-hidden="true">·</span>
            <FormattedMessage id="auth.eyebrow" defaultMessage="Runs on this computer" />
          </p>
          <h2 className="login__headline">
            <FormattedMessage id="auth.heroLead" defaultMessage="Your AI coworkers." />
            <span>
              <FormattedMessage id="auth.heroTail" defaultMessage="Always a step ahead." />
            </span>
          </h2>
          <p className="login__lede">
            <FormattedMessage
              id="auth.heroBody"
              defaultMessage="Uggla runs on your own computer, does the work in the background, and stops to ask before anything that matters."
            />
          </p>
          <ul className="login__points">
            <li>
              <span className="login__point-icon" aria-hidden="true">
                <Monitor size={14} />
              </span>
              <FormattedMessage
                id="auth.pointOwn"
                defaultMessage="Runs on your machine, with your files and your browser."
              />
            </li>
            <li>
              <span className="login__point-icon" aria-hidden="true">
                <ShieldCheck size={14} />
              </span>
              <FormattedMessage
                id="auth.pointAsk"
                defaultMessage="Reads and searches freely; asks before sending, deleting or spending."
              />
            </li>
            <li>
              <span className="login__point-icon" aria-hidden="true">
                <Users size={14} />
              </span>
              <FormattedMessage
                id="auth.pointTeam"
                defaultMessage="Bots hand work to each other and report back in the chat."
              />
            </li>
          </ul>
        </section>

        <section className="login__core" aria-hidden="true">
          <div className="login__orbit" style={{ width: coreSize, height: coreSize }}>
            <span className="login__orbit-ring login__orbit-ring--outer" />
            <span className="login__orbit-ring login__orbit-ring--inner" />
            <span className="login__orbit-sweep" />
            <Constellation size={coreSize} points={150} className="login__ring">
              <span
                className="login__ring-owl"
                style={{ width: Math.round(coreSize * 0.32), height: Math.round(coreSize * 0.32) }}
              >
                <BrandMark size={Math.round(coreSize * 0.16)} />
              </span>
            </Constellation>
          </div>
          <LoginDemo />
        </section>

        <section className="login__panel stack">
          <header className="stack login__panel-head">
            <h1 className="login__title">
              <FormattedMessage id="auth.signInTitle" />
            </h1>
            <p className="login__welcome">
              <FormattedMessage id="auth.welcomeBack" defaultMessage="Welcome back." />
            </p>
            <ServerStatus api={api} />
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

          {ssoEnabled ? (
            <>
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
              <p className="login__or" role="separator">
                <FormattedMessage id="auth.or" defaultMessage="or" />
              </p>
            </>
          ) : null}

          {passwordMode ? (
            <>
              <form
                className="stack"
                noValidate
                onSubmit={(event) => {
                  void handlePasswordLogin(event);
                }}
              >
                <Input
                  id="login-username"
                  name="username"
                  type="text"
                  autoComplete="username"
                  label={intl.formatMessage({ id: "auth.username", defaultMessage: "Username" })}
                  value={username}
                  required
                  onChange={(event) => {
                    setUsername(event.target.value);
                  }}
                />
                <div className="login__field">
                  <Input
                    id="login-password"
                    name="password"
                    type={showPassword ? "text" : "password"}
                    autoComplete="current-password"
                    label={intl.formatMessage({ id: "auth.password", defaultMessage: "Password" })}
                    value={password}
                    required
                    onKeyDown={onKey}
                    onKeyUp={onKey}
                    onChange={(event) => {
                      setPassword(event.target.value);
                    }}
                  />
                  <button
                    type="button"
                    className="login__reveal"
                    aria-pressed={showPassword}
                    aria-label={intl.formatMessage({
                      id: "auth.revealPassword",
                      defaultMessage: "Show password",
                    })}
                    onClick={() => {
                      setShowPassword((prev) => !prev);
                    }}
                  >
                    {showPassword ? (
                      <EyeOff size={16} aria-hidden="true" />
                    ) : (
                      <Eye size={16} aria-hidden="true" />
                    )}
                  </button>
                </div>
                {capsLock ? <CapsLockHint /> : null}
                <p className="login__hint">
                  <FormattedMessage
                    id="auth.firstTimeHint"
                    defaultMessage="First time here? Sign in with admin and admin on this computer. You will choose your own password next."
                  />
                </p>
                <Button type="submit" variant="primary" disabled={isLoggingIn}>
                  {isLoggingIn ? (
                    <FormattedMessage id="auth.signingIn" />
                  ) : (
                    <>
                      <FormattedMessage id="auth.signIn" defaultMessage="Sign in" />
                      <ArrowRight size={16} aria-hidden="true" className="login__arrow" />
                    </>
                  )}
                </Button>
              </form>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  setUseToken(true);
                }}
              >
                <FormattedMessage
                  id="auth.useToken"
                  defaultMessage="Use the install token instead"
                />
              </Button>
            </>
          ) : (
            <>
              <form
                className="stack"
                noValidate
                onSubmit={(event) => {
                  void handleLocalLogin(event);
                }}
              >
                <div className="login__field">
                  <Input
                    id="local-install-token"
                    name="install_token"
                    type={showToken ? "text" : "password"}
                    autoComplete="current-password"
                    label={intl.formatMessage({ id: "auth.localTokenLabel" })}
                    placeholder={intl.formatMessage({ id: "auth.localTokenPlaceholder" })}
                    hint={intl.formatMessage({
                      id: "auth.localTokenHint",
                      defaultMessage:
                        "The token printed when you installed Uggla. It is never saved in the browser or the address bar.",
                    })}
                    value={localToken}
                    required
                    onKeyDown={onKey}
                    onKeyUp={onKey}
                    onChange={(event) => {
                      setLocalToken(event.target.value);
                      if (tokenError !== null) {
                        setTokenError(null);
                      }
                    }}
                    {...(tokenError !== null ? { error: tokenError } : {})}
                  />
                  <button
                    type="button"
                    className="login__reveal"
                    aria-pressed={showToken}
                    aria-label={intl.formatMessage({
                      id: "auth.revealToken",
                      defaultMessage: "Show what I typed",
                    })}
                    onClick={() => {
                      setShowToken((prev) => !prev);
                    }}
                  >
                    {showToken ? (
                      <EyeOff size={16} aria-hidden="true" />
                    ) : (
                      <Eye size={16} aria-hidden="true" />
                    )}
                  </button>
                </div>
                {capsLock ? <CapsLockHint /> : null}
                <Button type="submit" variant="primary" disabled={isLoggingIn}>
                  {isLoggingIn ? (
                    <FormattedMessage id="auth.signingIn" />
                  ) : (
                    <>
                      <FormattedMessage id="auth.signInLocalOwner" />
                      <ArrowRight size={16} aria-hidden="true" className="login__arrow" />
                    </>
                  )}
                </Button>
              </form>
              {session?.password_sign_in === true ? (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setUseToken(false);
                  }}
                >
                  <FormattedMessage
                    id="auth.usePassword"
                    defaultMessage="Use username and password"
                  />
                </Button>
              ) : null}
            </>
          )}
        </section>
      </div>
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
