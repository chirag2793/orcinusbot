import * as React from "react";
import { Check, Copy } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { Button, Card } from "../../components/ui";
import { clipboardOf } from "../../components/ErrorBoundary";
import { useUgglaApp } from "../../state/sessionStore";

/** The running server's version and edition, with a one-click summary for bug reports. */
export function AboutCard(): React.ReactElement {
  const intl = useIntl();
  const { api } = useUgglaApp();
  const [version, setVersion] = React.useState<string | null>(null);
  const [edition, setEdition] = React.useState<string | null>(null);
  const [copied, setCopied] = React.useState(false);

  React.useEffect(() => {
    let alive = true;
    api
      .getHealth()
      .then((health) => {
        if (alive) {
          setVersion(health.version ?? null);
          setEdition(health.edition ?? null);
        }
      })
      .catch(() => {
        // Shown as unknown; the rest of Settings still works.
      });
    return () => {
      alive = false;
    };
  }, [api]);

  const unknown = intl.formatMessage({ id: "settings.aboutUnknown", defaultMessage: "unknown" });
  const summary = `Uggla ${version ?? unknown} (${edition ?? unknown}) · ${navigator.userAgent}`;
  const clipboard = clipboardOf();

  return (
    <Card
      title={intl.formatMessage({ id: "settings.aboutTitle", defaultMessage: "About Uggla" })}
      description={intl.formatMessage({
        id: "settings.aboutDescription",
        defaultMessage: "This is a beta. Include these details when you report a problem.",
      })}
    >
      <dl className="settings__about" data-testid="about-details">
        <dt>
          <FormattedMessage id="settings.aboutVersion" defaultMessage="Version" />
        </dt>
        <dd>{version ?? unknown}</dd>
        <dt>
          <FormattedMessage id="settings.aboutEdition" defaultMessage="Edition" />
        </dt>
        <dd>{edition ?? unknown}</dd>
      </dl>
      {clipboard !== undefined ? (
        <Button
          type="button"
          variant="secondary"
          size="sm"
          onClick={() => {
            void clipboard.writeText(summary).then(() => {
              setCopied(true);
            });
          }}
        >
          {copied ? <Check size={16} aria-hidden="true" /> : <Copy size={16} aria-hidden="true" />}
          {copied ? (
            <FormattedMessage id="settings.aboutCopied" defaultMessage="Copied" />
          ) : (
            <FormattedMessage
              id="settings.aboutCopy"
              defaultMessage="Copy details for a bug report"
            />
          )}
        </Button>
      ) : null}
    </Card>
  );
}
