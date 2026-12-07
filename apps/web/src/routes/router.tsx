import * as React from "react";
import DOMPurify from "dompurify";
import {
  Link,
  Outlet,
  createBrowserHistory,
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  useLocation,
  useNavigate,
  type RouterHistory,
} from "@tanstack/react-router";
import {
  Bell,
  CalendarClock,
  Ellipsis,
  Gauge,
  KeyRound,
  Lock,
  Menu,
  MessageSquare,
  Monitor,
  Plug,
  Settings,
  ShieldCheck,
  User,
  X,
  type LucideIcon,
} from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { Badge, Banner, Button, Card, SkipLink, TooltipProvider } from "../components/ui";
import { BrandMark } from "../components/BrandMark";
import { usePendingApprovals } from "../features/approvals/usePendingApprovals";
import { AuthView } from "../features/auth/AuthView";
import { ConversationList } from "../features/chat/ConversationList";
import { useWorkspace, WorkspaceProvider } from "../features/chat/workspace";
import { SettingsView } from "../features/settings/SettingsView";
import { formatExplicitTimestamp } from "../i18n";
import { useOrcinusApp } from "../state/sessionStore";

const LazyBotsAndChatView = React.lazy(() =>
  import("../features/chat/BotsAndChatView").then((m) => ({
    default: m.BotsAndChatView,
  })),
);

const LazyLiveViewPanel = React.lazy(() =>
  import("../features/liveview/LiveViewPanel").then((m) => ({
    default: m.LiveViewPanel,
  })),
);

const LazyApprovalsView = React.lazy(() =>
  import("../features/approvals/ApprovalsView").then((m) => ({
    default: m.ApprovalsView,
  })),
);

const LazyRoutinesView = React.lazy(() =>
  import("../features/routines/RoutinesView").then((m) => ({
    default: m.RoutinesView,
  })),
);

const LazyUsageView = React.lazy(() =>
  import("../features/usage/UsageView").then((m) => ({
    default: m.UsageView,
  })),
);

const LazyVaultView = React.lazy(() =>
  import("../features/vault/VaultView").then((m) => ({
    default: m.VaultView,
  })),
);

const LazyConnectorsView = React.lazy(() =>
  import("../features/connectors/ConnectorsView").then((m) => ({
    default: m.ConnectorsView,
  })),
);

export type AppRoutePath =
  | "/"
  | "/auth"
  | "/bots"
  | "/chat"
  | "/liveview"
  | "/approvals"
  | "/routines"
  | "/usage"
  | "/vault"
  | "/connectors"
  | "/settings";

interface NavItemConfig {
  readonly to: Exclude<AppRoutePath, "/">;
  readonly testId: string;
  readonly messageId: string;
  readonly icon: LucideIcon;
  readonly requiredRoles?: readonly string[];
}

const OPERATORS = ["owner", "admin", "operator"] as const;
const ADMINS = ["owner", "admin"] as const;

const WORK_ITEMS: readonly NavItemConfig[] = [
  { to: "/chat", testId: "nav-chat", messageId: "nav.chat", icon: MessageSquare },
  {
    to: "/approvals",
    testId: "nav-approvals",
    messageId: "nav.approvals",
    icon: ShieldCheck,
    requiredRoles: OPERATORS,
  },
  {
    to: "/liveview",
    testId: "nav-liveview",
    messageId: "nav.liveView",
    icon: Monitor,
    requiredRoles: OPERATORS,
  },
  { to: "/routines", testId: "nav-routines", messageId: "nav.routines", icon: CalendarClock },
];

const MANAGE_ITEMS: readonly NavItemConfig[] = [
  { to: "/usage", testId: "nav-usage", messageId: "nav.usage", icon: Gauge },
  {
    to: "/vault",
    testId: "nav-vault",
    messageId: "nav.vault",
    icon: KeyRound,
    requiredRoles: ADMINS,
  },
  {
    to: "/connectors",
    testId: "nav-connectors",
    messageId: "nav.connectors",
    icon: Plug,
    requiredRoles: ADMINS,
  },
  { to: "/settings", testId: "nav-settings", messageId: "nav.settings", icon: Settings },
];

const ACCOUNT_ITEM: NavItemConfig = {
  to: "/auth",
  testId: "nav-auth",
  messageId: "nav.account",
  icon: User,
};

const CHAT_PATHS: readonly string[] = ["/", "/chat", "/bots"];

function RouteLoadingFallback(): React.ReactElement {
  return (
    <div role="status" className="ui-card">
      <FormattedMessage id="common.loading" />
    </div>
  );
}

function HomeRouteView(): React.ReactElement {
  const { session, loginEnabled } = useOrcinusApp();
  if (!loginEnabled || session?.authenticated) {
    return <LazyBotsAndChatView />;
  }
  return <AuthView />;
}

function AuthRouteView(): React.ReactElement {
  const { loginEnabled } = useOrcinusApp();
  return loginEnabled ? <AuthView /> : <LazyBotsAndChatView />;
}

function ProtectedRoute({ children }: { readonly children: React.ReactNode }): React.ReactElement {
  const { session, loginEnabled } = useOrcinusApp();
  if (loginEnabled && !session?.authenticated) {
    return <AuthView />;
  }
  return <>{children}</>;
}

export interface AppShellProps {
  readonly children?: React.ReactNode;
}

export function AppShell({ children }: AppShellProps = {}): React.ReactElement {
  const intl = useIntl();
  const location = useLocation();
  const {
    loginEnabled,
    session,
    sessionExpired,
    signOut,
    ws,
    wsState,
    density,
    timeZone,
    notifications,
    dismissNotification,
    hasRole,
  } = useOrcinusApp();

  const [mobileMenuOpen, setMobileMenuOpen] = React.useState(false);
  const [notificationsOpen, setNotificationsOpen] = React.useState(false);
  const [isSigningOut, setIsSigningOut] = React.useState(false);

  React.useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.setAttribute("data-density", density);
    }
  }, [density]);

  React.useEffect(() => {
    if (session?.authenticated) {
      ws.connect();
    }
  }, [session?.authenticated, ws]);

  const currentPath = location.pathname;
  const isAuthRoute = currentPath === "/auth";
  const navigate = useNavigate();
  const pendingCount = usePendingApprovals(10_000, currentPath).pending.length;

  const renderNavItem = (item: NavItemConfig): React.ReactElement => {
    const Icon = item.icon;
    const isActive =
      currentPath === item.to || (item.to === "/chat" && CHAT_PATHS.includes(currentPath));
    const isRoleRestricted = Boolean(item.requiredRoles) && !hasRole(item.requiredRoles ?? []);
    const showCount = item.to === "/approvals" && pendingCount > 0;

    return (
      <li key={item.to}>
        <Link
          to={item.to}
          data-testid={item.testId}
          aria-current={isActive ? "page" : undefined}
          aria-describedby={showCount ? "nav-pending-approvals" : undefined}
          className="app-nav__link"
          onClick={() => {
            setMobileMenuOpen(false);
          }}
        >
          <Icon size={18} aria-hidden="true" />
          <span>
            <FormattedMessage id={item.messageId} />
          </span>
          {showCount ? (
            <span className="app-nav__trailing app-nav__count" aria-hidden="true">
              {pendingCount}
            </span>
          ) : null}
          {isRoleRestricted ? (
            <span className="app-nav__trailing">
              <Badge
                variant="neutral"
                aria-label={intl.formatMessage({
                  id: "shell.roleRestrictedBadge",
                  defaultMessage: "Role restricted",
                })}
              >
                <Lock size={12} aria-hidden="true" />
              </Badge>
            </span>
          ) : null}
        </Link>
        {showCount ? (
          <span id="nav-pending-approvals" className="sr-only">
            <FormattedMessage
              id="nav.pendingApprovals"
              defaultMessage="{count} pending"
              values={{ count: pendingCount }}
            />
          </span>
        ) : null}
      </li>
    );
  };

  const handleSignOut = async (): Promise<void> => {
    setIsSigningOut(true);
    try {
      await signOut();
    } finally {
      setIsSigningOut(false);
    }
  };

  const wsLabel =
    wsState === "connected"
      ? intl.formatMessage({
          id: "shell.wsConnected",
          defaultMessage: "Connected",
        })
      : wsState === "connecting"
        ? intl.formatMessage({
            id: "shell.wsConnecting",
            defaultMessage: "Connecting",
          })
        : wsState === "reconnecting"
          ? intl.formatMessage({
              id: "shell.wsReconnecting",
              defaultMessage: "Reconnecting",
            })
          : intl.formatMessage({
              id: "shell.wsDisconnected",
              defaultMessage: "Disconnected",
            });

  const signedIn = Boolean(session?.authenticated);
  const closeMenu = (): void => {
    setMobileMenuOpen(false);
  };

  return (
    <TooltipProvider>
      <WorkspaceProvider>
        <div className={`app-shell${signedIn ? "" : " app-shell--signed-out"}`}>
          <SkipLink href="#main-content" />

          {signedIn ? (
            <aside className="app-nav" data-testid="app-nav">
              <div className="app-nav__brand">
                <Link to="/" className="app-nav__logo" onClick={closeMenu}>
                  <BrandMark />
                  <span>OrcinusBot</span>
                </Link>

                <button
                  type="button"
                  className="icon-button app-nav__toggle"
                  aria-expanded={mobileMenuOpen}
                  aria-controls="primary-navigation"
                  aria-label={
                    mobileMenuOpen
                      ? intl.formatMessage({ id: "nav.menuClose" })
                      : intl.formatMessage({ id: "nav.menuOpen" })
                  }
                  onClick={() => {
                    setMobileMenuOpen((prev) => !prev);
                  }}
                >
                  {mobileMenuOpen ? (
                    <X size={18} aria-hidden="true" />
                  ) : (
                    <Menu size={18} aria-hidden="true" />
                  )}
                </button>
              </div>

              <nav
                id="primary-navigation"
                aria-label="Primary"
                data-mobile-open={mobileMenuOpen ? "true" : "false"}
                className="app-nav__menu"
              >
                <ConversationList
                  onOpen={() => {
                    closeMenu();
                    if (!CHAT_PATHS.includes(currentPath)) {
                      void navigate({ to: "/chat" });
                    }
                  }}
                />
                <ul className="app-nav__list">
                  {WORK_ITEMS.map(renderNavItem)}
                  {loginEnabled ? renderNavItem(ACCOUNT_ITEM) : null}
                </ul>
                <details
                  className="app-nav__manage"
                  open={MANAGE_ITEMS.some((item) => item.to === currentPath) || undefined}
                >
                  <summary className="app-nav__link">
                    <Ellipsis size={18} aria-hidden="true" />
                    <FormattedMessage id="nav.manage" defaultMessage="Manage" />
                  </summary>
                  <ul className="app-nav__list">{MANAGE_ITEMS.map(renderNavItem)}</ul>
                </details>
                <div className="app-nav__footer">
                  <span className="conn" data-state={wsState} data-testid="ws-status-badge">
                    {wsLabel}
                  </span>
                  <span className="app-nav__who">{session?.display_name ?? session?.org_id}</span>
                  <button
                    type="button"
                    className="icon-button"
                    aria-expanded={notificationsOpen}
                    aria-controls="shell-notifications-panel"
                    aria-label={intl.formatMessage(
                      {
                        id: "shell.notificationsButton",
                        defaultMessage: "Notifications ({count})",
                      },
                      { count: notifications.length },
                    )}
                    onClick={() => {
                      setNotificationsOpen((prev) => !prev);
                      closeMenu();
                    }}
                  >
                    <Bell size={16} aria-hidden="true" />
                    {notifications.length > 0 ? (
                      <span className="app-nav__dot" aria-hidden="true" />
                    ) : null}
                  </button>
                  {loginEnabled && !isAuthRoute ? (
                    <button
                      type="button"
                      className="side-action"
                      data-testid="sign-out-button"
                      disabled={isSigningOut}
                      onClick={() => {
                        void handleSignOut();
                      }}
                    >
                      <FormattedMessage id="nav.signOut" />
                    </button>
                  ) : null}
                </div>
              </nav>
            </aside>
          ) : null}

          <div className="app-main">
            {signedIn ? null : (
              <header className="app-signed-out">
                <BrandMark />
                <Badge variant="neutral">
                  <FormattedMessage id="shell.signedOutBadge" defaultMessage="Signed out" />
                </Badge>
              </header>
            )}

            {notificationsOpen ? (
              <section
                id="shell-notifications-panel"
                aria-label={intl.formatMessage({
                  id: "shell.notificationsPanelLabel",
                  defaultMessage: "Notifications",
                })}
              >
                <Card
                  title={intl.formatMessage({
                    id: "shell.notificationsTitle",
                    defaultMessage: "In-app notifications",
                  })}
                  headerActions={
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => {
                        setNotificationsOpen(false);
                      }}
                    >
                      <FormattedMessage id="common.close" />
                    </Button>
                  }
                >
                  {notifications.length === 0 ? (
                    <p>
                      <FormattedMessage
                        id="shell.notificationsEmpty"
                        defaultMessage="No notifications."
                      />
                    </p>
                  ) : (
                    <div className="stack">
                      {notifications.map((note) => (
                        <Banner
                          key={note.id}
                          variant={note.severity}
                          title={note.title}
                          actions={
                            <div className="cluster">
                              {note.route ? (
                                <Button asChild variant="secondary" size="sm">
                                  <Link
                                    to={note.route as AppRoutePath}
                                    onClick={() => {
                                      setNotificationsOpen(false);
                                    }}
                                  >
                                    <FormattedMessage
                                      id="shell.openNotificationRoute"
                                      defaultMessage="Open"
                                    />
                                  </Link>
                                </Button>
                              ) : null}
                              <Button
                                variant="ghost"
                                size="sm"
                                onClick={() => {
                                  dismissNotification(note.id);
                                }}
                              >
                                <FormattedMessage
                                  id="shell.dismissNotification"
                                  defaultMessage="Dismiss"
                                />
                              </Button>
                            </div>
                          }
                        >
                          <p>{note.detail}</p>
                          <p>{formatExplicitTimestamp(note.createdAt, timeZone)}</p>
                        </Banner>
                      ))}
                    </div>
                  )}
                </Card>
              </section>
            ) : null}

            {sessionExpired && !isAuthRoute ? (
              <Banner
                variant="warning"
                role="alert"
                data-testid="session-expired-banner"
                title={<FormattedMessage id="auth.sessionExpired" />}
                actions={
                  <Button asChild variant="secondary" size="sm">
                    <Link to="/auth">
                      <FormattedMessage id="auth.signInTitle" />
                    </Link>
                  </Button>
                }
              />
            ) : null}

            <main
              id="main-content"
              tabIndex={-1}
              className={`app-content${CHAT_PATHS.includes(currentPath) && signedIn ? " app-content--chat" : ""}`}
            >
              <React.Suspense fallback={<RouteLoadingFallback />}>
                {children ?? <Outlet />}
              </React.Suspense>
            </main>
          </div>
        </div>
      </WorkspaceProvider>
    </TooltipProvider>
  );
}

const rootRoute = createRootRoute({
  component: () => <AppShell />,
});

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  component: HomeRouteView,
});

const authRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/auth",
  component: AuthRouteView,
});

const botsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/bots",
  component: () => (
    <ProtectedRoute>
      <LazyBotsAndChatView />
    </ProtectedRoute>
  ),
});

/** A bot's computer has the bot's id, so the page follows the bot selected in the sidebar. */
function SelectedBotLiveView(): React.ReactElement {
  const { selectedBot } = useWorkspace();
  return (
    <LazyLiveViewPanel
      key={selectedBot?.id ?? "none"}
      {...(selectedBot ? { sandboxId: selectedBot.id } : {})}
    />
  );
}

const chatRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/chat",
  component: () => (
    <ProtectedRoute>
      <LazyBotsAndChatView />
    </ProtectedRoute>
  ),
});

const liveViewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/liveview",
  component: () => (
    <ProtectedRoute>
      <SelectedBotLiveView />
    </ProtectedRoute>
  ),
});

const approvalsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/approvals",
  component: () => (
    <ProtectedRoute>
      <LazyApprovalsView />
    </ProtectedRoute>
  ),
});

const routinesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/routines",
  component: () => (
    <ProtectedRoute>
      <LazyRoutinesView />
    </ProtectedRoute>
  ),
});

const usageRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/usage",
  component: () => (
    <ProtectedRoute>
      <LazyUsageView />
    </ProtectedRoute>
  ),
});

const vaultRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/vault",
  component: () => (
    <ProtectedRoute>
      <LazyVaultView />
    </ProtectedRoute>
  ),
});

const connectorsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/connectors",
  component: () => (
    <ProtectedRoute>
      <LazyConnectorsView />
    </ProtectedRoute>
  ),
});

const settingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/settings",
  component: () => (
    <ProtectedRoute>
      <SettingsView />
    </ProtectedRoute>
  ),
});

const routeTree = rootRoute.addChildren([
  indexRoute,
  authRoute,
  botsRoute,
  chatRoute,
  liveViewRoute,
  approvalsRoute,
  routinesRoute,
  usageRoute,
  vaultRoute,
  connectorsRoute,
  settingsRoute,
]);

const TRUSTED_HTML_ALLOWED_TAGS: string[] = [
  "p",
  "br",
  "strong",
  "em",
  "code",
  "pre",
  "ul",
  "ol",
  "li",
  "blockquote",
  "a",
  "h1",
  "h2",
  "h3",
  "h4",
  "table",
  "thead",
  "tbody",
  "tr",
  "th",
  "td",
];

const TRUSTED_HTML_ALLOWED_ATTR: string[] = ["href", "title", "target", "rel"];

interface TrustedTypePolicyFactoryLike {
  readonly defaultPolicy?: unknown;
  createPolicy(
    policyName: string,
    policyOptions: {
      readonly createHTML?: (input: string) => string;
    },
  ): unknown;
}

function ensureDefaultTrustedTypesPolicy(): void {
  if (typeof window === "undefined") {
    return;
  }
  const win = window as unknown as {
    readonly trustedTypes?: TrustedTypePolicyFactoryLike;
  };
  const tt = win.trustedTypes;
  if (!tt || tt.defaultPolicy) {
    return;
  }
  try {
    tt.createPolicy("default", {
      createHTML: (dirty: string) =>
        DOMPurify.sanitize(dirty, {
          ALLOWED_TAGS: TRUSTED_HTML_ALLOWED_TAGS,
          ALLOWED_ATTR: TRUSTED_HTML_ALLOWED_ATTR,
          FORBID_TAGS: [
            "script",
            "style",
            "iframe",
            "object",
            "embed",
            "form",
            "input",
            "svg",
            "math",
          ],
          FORBID_ATTR: ["style", "onerror", "onload", "onclick", "onmouseover"],
          ALLOW_DATA_ATTR: false,
          ALLOW_ARIA_ATTR: false,
          ALLOW_UNKNOWN_PROTOCOLS: false,
        }),
    });
  } catch {
    // Policy already registered or TrustedTypes unavailable.
  }
}

export function createAppRouter(history?: RouterHistory) {
  ensureDefaultTrustedTypesPolicy();
  const resolvedHistory =
    history ??
    (typeof window !== "undefined"
      ? createBrowserHistory()
      : createMemoryHistory({ initialEntries: ["/"] }));

  return createRouter({
    routeTree,
    history: resolvedHistory,
    defaultNotFoundComponent: () => (
      <Banner variant="warning" role="status" title={<FormattedMessage id="error.notFound" />} />
    ),
  });
}

export type AppRouter = ReturnType<typeof createAppRouter>;
