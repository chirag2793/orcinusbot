import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import { Badge, Banner, Button } from "../../components/ui";
import type { LocalBrowserStatus } from "../../api/types";
import { useUgglaApp } from "../../state/sessionStore";

const DEFAULT_MINUTES = 60;

export interface LocalBrowserControlProps {
  readonly botId: string;
}

/**
 * Gives the bot a visible browser on this computer. It is off until the user turns it on, it
 * ends by itself, and the stop button closes it at once.
 */
export function LocalBrowserControl({ botId }: LocalBrowserControlProps): React.ReactElement {
  const intl = useIntl();
  const { api, timeZone } = useUgglaApp();
  const [status, setStatus] = React.useState<LocalBrowserStatus | null>(null);
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [notOpenYet, setNotOpenYet] = React.useState(false);

  React.useEffect(() => {
    let cancelled = false;
    api
      .getLocalBrowser(botId)
      .then((s) => {
        if (!cancelled) {
          setStatus(s);
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : "Could not load the local browser state");
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api, botId]);

  const run = async (action: () => Promise<LocalBrowserStatus | null>): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      const next = await action();
      setStatus((prev) => next ?? (prev ? { ...prev, active: false, expires_at: null } : prev));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not update the local browser");
    } finally {
      setBusy(false);
    }
  };

  const showWindow = async (): Promise<void> => {
    setError(null);
    try {
      const { shown } = await api.focusLocalBrowser(botId);
      setNotOpenYet(!shown);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not show the browser window");
    }
  };

  const until =
    status?.expires_at !== null && status?.expires_at !== undefined
      ? new Intl.DateTimeFormat(intl.locale, {
          hour: "2-digit",
          minute: "2-digit",
          timeZone,
        }).format(new Date(status.expires_at))
      : "";

  return (
    <section
      className="stack"
      aria-label={intl.formatMessage({ id: "localBrowser.title", defaultMessage: "Local browser" })}
    >
      <h3 style={{ margin: 0, fontSize: "var(--text-md)" }}>
        <FormattedMessage id="localBrowser.title" defaultMessage="Local browser" />
      </h3>
      {status === null ? null : !status.available ? (
        <p style={{ margin: 0 }}>
          <FormattedMessage
            id="localBrowser.unavailable"
            defaultMessage="No Chrome, Chromium, Brave or Edge was found on this computer. Install one, or set UGGLA_LOCAL_BROWSER_BIN to its path."
          />
        </p>
      ) : status.active ? (
        <>
          <p className="cluster" style={{ margin: 0 }}>
            <Badge variant="success">
              <FormattedMessage id="localBrowser.on" defaultMessage="On" />
            </Badge>
            <span>
              <FormattedMessage
                id="localBrowser.onUntil"
                defaultMessage="On until {time}"
                values={{ time: until }}
              />
            </span>
          </p>
          <p style={{ margin: 0 }}>
            <FormattedMessage
              id="localBrowser.windowLabel"
              defaultMessage="Its window's title says the bot is using it."
            />
          </p>
          {notOpenYet ? (
            <p role="status" style={{ margin: 0 }}>
              <FormattedMessage
                id="localBrowser.notOpenYet"
                defaultMessage="The window opens when the bot visits its first page."
              />
            </p>
          ) : null}
          <div className="cluster">
            <Button size="sm" variant="secondary" disabled={busy} onClick={() => void showWindow()}>
              <FormattedMessage id="localBrowser.show" defaultMessage="Show window" />
            </Button>
            <Button
              variant="danger"
              size="sm"
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  await api.revokeLocalBrowser(botId);
                  return null;
                })
              }
            >
              <FormattedMessage id="localBrowser.stop" defaultMessage="Stop and close" />
            </Button>
          </div>
        </>
      ) : (
        <>
          <p style={{ margin: 0 }}>
            <FormattedMessage
              id="localBrowser.explain"
              defaultMessage="Lets the bot use a real browser window on this computer, with its own profile that you sign in to. It can reach any public site, never your private network. It is off until you turn it on and ends by itself."
            />
          </p>
          <Button
            size="sm"
            disabled={busy}
            onClick={() => void run(() => api.enableLocalBrowser(botId, DEFAULT_MINUTES))}
          >
            <FormattedMessage id="localBrowser.turnOn" defaultMessage="Turn on for 1 hour" />
          </Button>
        </>
      )}
      {error ? (
        <Banner variant="danger" role="alert">
          {error}
        </Banner>
      ) : null}
    </section>
  );
}
