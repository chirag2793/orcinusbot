import * as React from "react";
import { CheckCircle2, CircleAlert, Loader2, ShieldCheck } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import type { UgglaApiClient } from "../../api/client";

/** Sign-in helpers: is the server there, is Caps Lock on, and a short demo of a bot at work. */

type Reach = "checking" | "up" | "down";

/**
 * Shows whether this computer's Uggla server answers, so a failed sign-in is not a mystery.
 * Checks again every 5 seconds while it is down, and stops once it answers.
 */
export function ServerStatus({ api }: { readonly api: UgglaApiClient }): React.ReactElement {
  const [reach, setReach] = React.useState<Reach>("checking");

  React.useEffect(() => {
    let alive = true;
    let timer: number | undefined;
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
      setReach(up ? "up" : "down");
      if (!up) {
        timer = window.setTimeout(() => {
          void check();
        }, 5000);
      }
    };
    void check();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [api]);

  return (
    <p className={`login__status login__status--${reach}`} role="status">
      {reach === "checking" ? (
        <>
          <Loader2 size={14} aria-hidden="true" className="login__status-spin" />
          <FormattedMessage id="auth.serverChecking" defaultMessage="Looking for the server…" />
        </>
      ) : reach === "up" ? (
        <>
          <CheckCircle2 size={14} aria-hidden="true" />
          <FormattedMessage
            id="auth.serverUp"
            defaultMessage="Server is running on this computer"
          />
        </>
      ) : (
        <>
          <CircleAlert size={14} aria-hidden="true" />
          <FormattedMessage
            id="auth.serverDown"
            defaultMessage="Can't reach the server. Start it with the start script, then try again."
          />
        </>
      )}
    </p>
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
    <p className="login__caps" role="status">
      <CircleAlert size={14} aria-hidden="true" />
      <FormattedMessage id="auth.capsLock" defaultMessage="Caps Lock is on" />
    </p>
  );
}

interface DemoScript {
  readonly ask: string;
  readonly step: string;
  readonly done: string;
  readonly approval: boolean;
}

function reducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

/**
 * A little conversation that plays itself: a request is typed, the bot works, then it reports
 * back or stops to ask. Decorative, so it is hidden from screen readers; the points beside it say
 * the same in words. With reduced motion the first exchange is shown complete.
 */
export function LoginDemo(): React.ReactElement {
  const intl = useIntl();
  const scripts: DemoScript[] = React.useMemo(
    () => [
      {
        ask: intl.formatMessage({
          id: "auth.demoAsk1",
          defaultMessage: "Compare three suppliers and put the prices in a table",
        }),
        step: intl.formatMessage({ id: "auth.demoStep1", defaultMessage: "Reading 3 websites" }),
        done: intl.formatMessage({
          id: "auth.demoDone1",
          defaultMessage: "Done. The table is in suppliers.md.",
        }),
        approval: false,
      },
      {
        ask: intl.formatMessage({
          id: "auth.demoAsk2",
          defaultMessage: "Email the summary to the team",
        }),
        step: intl.formatMessage({ id: "auth.demoStep2", defaultMessage: "Drafting the email" }),
        done: intl.formatMessage({
          id: "auth.demoDone2",
          defaultMessage: "Ready to send to 4 people. Send it?",
        }),
        approval: true,
      },
    ],
    [intl],
  );
  const still = React.useMemo(reducedMotion, []);
  const [index, setIndex] = React.useState(0);
  const [typed, setTyped] = React.useState(still ? Number.POSITIVE_INFINITY : 0);
  const [phase, setPhase] = React.useState<"typing" | "working" | "done">(
    still ? "done" : "typing",
  );
  const script = scripts[index % scripts.length] ?? scripts[0];

  React.useEffect(() => {
    if (still || script === undefined) {
      return undefined;
    }
    let timer: number;
    if (phase === "typing") {
      timer = window.setTimeout(
        () => {
          if (typed >= script.ask.length) {
            setPhase("working");
          } else {
            setTyped((n) => n + 1);
          }
        },
        typed >= script.ask.length ? 400 : 38,
      );
    } else if (phase === "working") {
      timer = window.setTimeout(() => {
        setPhase("done");
      }, 1600);
    } else {
      timer = window.setTimeout(() => {
        setIndex((n) => n + 1);
        setTyped(0);
        setPhase("typing");
      }, 3200);
    }
    return () => {
      window.clearTimeout(timer);
    };
  }, [phase, typed, script, still]);

  if (script === undefined) {
    return <></>;
  }

  return (
    <div className="login-demo" aria-hidden="true">
      <div className="login-demo__msg login-demo__msg--you">
        {script.ask.slice(0, typed)}
        {phase === "typing" ? <span className="login-demo__caret" /> : null}
      </div>
      {phase !== "typing" ? (
        <div className="login-demo__msg login-demo__msg--bot">
          {phase === "working" ? (
            <span className="shimmer-text">{script.step}…</span>
          ) : (
            <>
              {script.done}
              {script.approval ? (
                <span className="login-demo__approval">
                  <ShieldCheck size={12} />
                  <FormattedMessage id="auth.demoApproval" defaultMessage="Waiting for you" />
                </span>
              ) : null}
            </>
          )}
        </div>
      ) : null}
    </div>
  );
}
