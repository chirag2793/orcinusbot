import * as React from "react";
import { FormattedMessage } from "react-intl";
import { Banner, Button } from "../../components/ui";
import { useUgglaApp } from "../../state/sessionStore";

const SKIPPED_KEY = "uggla.update-skipped";

function readSkipped(): string | null {
  try {
    return globalThis.localStorage.getItem(SKIPPED_KEY);
  } catch {
    return null;
  }
}

/** Tells the person a newer release exists, once, without getting in the way: "Remind me later"
 *  hides it until the next visit and "Skip this version" until a still newer one is out. The
 *  server only informs; installing is left to the person (or the desktop app's own updater). */
export function UpdateBanner(): React.ReactElement | null {
  const { api, session } = useUgglaApp();
  const signedIn = session?.authenticated === true;
  const [latest, setLatest] = React.useState<string | null>(null);
  const [notes, setNotes] = React.useState<string | null>(null);
  const [url, setUrl] = React.useState<string | null>(null);
  const [hidden, setHidden] = React.useState(false);

  React.useEffect(() => {
    if (!signedIn) {
      return;
    }
    let cancelled = false;
    api
      .getUpdates()
      .then((status) => {
        if (!cancelled && status.available && status.latest !== null) {
          setLatest(status.latest);
          setNotes(status.notes);
          setUrl(status.url);
        }
      })
      .catch(() => {
        // An older server without update checks: nothing to announce.
      });
    return () => {
      cancelled = true;
    };
  }, [api, signedIn]);

  if (latest === null || hidden || readSkipped() === latest) {
    return null;
  }
  return (
    <Banner
      variant="info"
      role="status"
      data-testid="update-banner"
      title={
        <FormattedMessage
          id="update.available"
          defaultMessage="Uggla {version} is available"
          values={{ version: latest }}
        />
      }
      actions={
        <>
          {url !== null ? (
            <Button asChild variant="secondary" size="sm">
              <a href={url} target="_blank" rel="noopener noreferrer">
                <FormattedMessage id="update.whatsNew" defaultMessage="What's new" />
              </a>
            </Button>
          ) : null}
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              setHidden(true);
            }}
          >
            <FormattedMessage id="update.later" defaultMessage="Remind me later" />
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              try {
                globalThis.localStorage.setItem(SKIPPED_KEY, latest);
              } catch {
                // Hiding for this visit still works.
              }
              setHidden(true);
            }}
          >
            <FormattedMessage id="update.skip" defaultMessage="Skip this version" />
          </Button>
        </>
      }
    >
      {notes !== null && notes !== "" ? <p className="update-banner__notes">{notes}</p> : null}
    </Banner>
  );
}
