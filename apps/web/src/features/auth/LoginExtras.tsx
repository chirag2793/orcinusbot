import * as React from "react";
import { CircleAlert, Loader2, TriangleAlert } from "lucide-react";
import { FormattedMessage } from "react-intl";
import type { UgglaApiClient } from "../../api/client";
import type { UiSession } from "../../api/types";

/** Sign-in helpers: is the server there, is Caps Lock on, and how strong is a new password. */

export type Reach = "checking" | "up" | "down";

/**
 * Whether this computer's Uggla server answers. Checks every 5 seconds while it is down and
 * every 15 while it is up, so the page notices either change. `onReconnect` runs when a server
 * that was down answers again.
 */
export function useServerReach(api: UgglaApiClient, onReconnect?: () => void): Reach {
  const [reach, setReach] = React.useState<Reach>("checking");
  const reconnect = React.useRef(onReconnect);
  React.useEffect(() => {
    reconnect.current = onReconnect;
  }, [onReconnect]);

  React.useEffect(() => {
    let alive = true;
    let timer: number | undefined;
    let last: Reach = "checking";
    const check = async (): Promise<void> => {
      let up = false;
      try {
        up = (await api.getHealth()).status === "ok";
      } catch {
        up = false;
      }
      if (!alive) {
        return;
      }
      const next: Reach = up ? "up" : "down";
      if (next === "up" && last === "down") {
        reconnect.current?.();
      }
      last = next;
      setReach(next);
      timer = window.setTimeout(
        () => {
          void check();
        },
        up ? 15000 : 5000,
      );
    };
    void check();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [api]);

  return reach;
}

/**
 * The server chip on the sign-in card: running and where it listens, open to the network, or
 * unreachable. The address comes from the server's own settings.
 */
export function ServerStatus({
  reach,
  session,
}: {
  readonly reach: Reach;
  readonly session: UiSession | null;
}): React.ReactElement {
  const addr = session?.listen_addr;
  const exposed = session?.listen_exposed === true;
  const tone = reach === "up" && exposed ? "exposed" : reach;
  return (
    <div className={`signin__status signin__status--${tone}`} role="status">
      {reach === "checking" ? (
        <>
          <Loader2 size={14} aria-hidden="true" className="signin__status-spin" />
          <span>
            <FormattedMessage id="auth.serverChecking" defaultMessage="Looking for the server…" />
          </span>
        </>
      ) : reach === "down" ? (
        <>
          <CircleAlert size={15} aria-hidden="true" />
          <span>
            <strong>
              <FormattedMessage
                id="auth.serverDownTitle"
                defaultMessage="Can't reach the server."
              />
            </strong>{" "}
            <FormattedMessage
              id="auth.serverDownBody"
              defaultMessage="Start Uggla and this page will reconnect."
            />
          </span>
        </>
      ) : exposed ? (
        <>
          <TriangleAlert size={15} aria-hidden="true" />
          <span>
            <strong>
              <FormattedMessage id="auth.serverRunning" defaultMessage="Server running" />
            </strong>
            {addr ? (
              <FormattedMessage
                id="auth.serverExposed"
                defaultMessage=" · open to your network ({addr})"
                values={{ addr }}
              />
            ) : null}
            <span className="signin__status-more">
              <FormattedMessage
                id="auth.serverExposedHint"
                defaultMessage="Other devices can reach this page. Bind to 127.0.0.1 unless you mean to share it."
              />
            </span>
          </span>
        </>
      ) : (
        <>
          <span className="signin__status-dot" aria-hidden="true" />
          <span>
            <strong>
              <FormattedMessage id="auth.serverRunning" defaultMessage="Server running" />
            </strong>
            {addr ? (
              <FormattedMessage
                id="auth.serverLocal"
                defaultMessage=" · local only ({addr})"
                values={{ addr }}
              />
            ) : null}
          </span>
        </>
      )}
    </div>
  );
}

/** Tracks Caps Lock from key events in a field, so the person is warned before a failed try. */
export function useCapsLock(): {
  readonly capsLock: boolean;
  readonly onKey: (event: React.KeyboardEvent<HTMLElement>) => void;
} {
  const [capsLock, setCapsLock] = React.useState(false);
  const onKey = React.useCallback((event: React.KeyboardEvent<HTMLElement>) => {
    if (typeof event.getModifierState === "function") {
      setCapsLock(event.getModifierState("CapsLock"));
    }
  }, []);
  return { capsLock, onKey };
}

export function CapsLockHint(): React.ReactElement {
  return (
    <p className="signin__caps" role="status">
      <CircleAlert size={14} aria-hidden="true" />
      <FormattedMessage id="auth.capsLock" defaultMessage="Caps Lock is on" />
    </p>
  );
}

/** The server's minimum, mirrored here so the hint and the server agree. */
export const MIN_PASSWORD_CHARS = 10;

/**
 * A rough strength score for a new password: 0 too short, 1 weak, 2 fair, 3 strong. Only a
 * hint; the server makes the real check.
 */
export function passwordStrength(password: string, username = ""): 0 | 1 | 2 | 3 {
  if (password.length < MIN_PASSWORD_CHARS) {
    return 0;
  }
  const lowered = password.toLowerCase();
  const name = username.trim().toLowerCase();
  if (
    (name.length > 0 && lowered.includes(name)) ||
    /^(.)\1+$/.test(password) ||
    /password|admin|qwerty|12345/.test(lowered)
  ) {
    return 1;
  }
  const kinds = [/[a-z]/, /[A-Z]/, /\d/, /[^A-Za-z0-9]/].filter((r) => r.test(password)).length;
  if (password.length >= 16 || (password.length >= 12 && kinds >= 3)) {
    return 3;
  }
  return kinds >= 2 ? 2 : 1;
}

export function StrengthHint({
  password,
  username,
}: {
  readonly password: string;
  readonly username: string;
}): React.ReactElement {
  const score = password.length === 0 ? 0 : passwordStrength(password, username);
  const level =
    password.length === 0 ? "empty" : (["short", "weak", "fair", "strong"][score] ?? "short");
  return (
    <span className={`signin__strength signin__strength--${level}`}>
      <span className="signin__meter" aria-hidden="true">
        <span />
        <span />
        <span />
      </span>
      <span>
        {score === 0 ? (
          <FormattedMessage id="auth.strengthShort" defaultMessage="Use at least 10 characters." />
        ) : score === 1 ? (
          <FormattedMessage
            id="auth.strengthWeak"
            defaultMessage="Weak: make it longer, or mix in numbers and symbols."
          />
        ) : score === 2 ? (
          <FormattedMessage id="auth.strengthFair" defaultMessage="Fair: longer is stronger." />
        ) : (
          <FormattedMessage id="auth.strengthStrong" defaultMessage="Strong." />
        )}
      </span>
    </span>
  );
}
