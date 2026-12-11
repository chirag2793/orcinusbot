import * as React from "react";
import { AlertTriangle, Copy, RefreshCw, RotateCcw } from "lucide-react";
import { IntlContext, type IntlShape } from "react-intl";
import { Button } from "./ui";

/** The clipboard, where the browser offers it (not on plain-http pages other than localhost). */
export function clipboardOf(): Clipboard | undefined {
  return typeof navigator === "undefined" ? undefined : (navigator as Partial<Navigator>).clipboard;
}

/** What a crashed screen shows. Works with or without the i18n provider above it. */
export function CrashScreen({
  error,
  onRetry,
}: {
  readonly error: unknown;
  readonly onRetry?: () => void;
}): React.ReactElement {
  // Outside the provider the context holds nothing, which the types do not admit.
  const intl = React.useContext(IntlContext) as IntlShape | null;
  const t = (id: string, fallback: string): string =>
    intl === null ? fallback : intl.formatMessage({ id, defaultMessage: fallback });
  const [copied, setCopied] = React.useState(false);
  const details = describe(error);
  const clipboard = clipboardOf();

  return (
    <div className="crash-screen" role="alert" data-testid="crash-screen">
      <AlertTriangle size={32} aria-hidden="true" className="crash-screen__icon" />
      <h1 className="crash-screen__title">
        {t("error.crashTitle", "This screen stopped working")}
      </h1>
      <p className="crash-screen__body">
        {t(
          "error.crashBody",
          "Your bots and their work are safe on the server. Try again, or reload the page.",
        )}
      </p>
      <div className="crash-screen__actions">
        {onRetry !== undefined ? (
          <Button variant="primary" onClick={onRetry}>
            <RotateCcw size={16} aria-hidden="true" />
            {t("error.retry", "Try again")}
          </Button>
        ) : null}
        <Button
          variant={onRetry === undefined ? "primary" : "secondary"}
          onClick={() => {
            window.location.reload();
          }}
        >
          <RefreshCw size={16} aria-hidden="true" />
          {t("error.reload", "Reload")}
        </Button>
        {clipboard !== undefined ? (
          <Button
            variant="ghost"
            onClick={() => {
              void clipboard.writeText(details).then(() => {
                setCopied(true);
              });
            }}
          >
            <Copy size={16} aria-hidden="true" />
            {copied ? t("error.copied", "Copied") : t("error.copyDetails", "Copy error details")}
          </Button>
        ) : null}
      </div>
    </div>
  );
}

/** Message and the first lines of the stack, for a bug report. Never includes app data. */
function describe(error: unknown): string {
  if (error instanceof Error) {
    const stack = (error.stack ?? "").split("\n").slice(0, 8).join("\n");
    return `${error.name}: ${error.message}\n${stack}\n${navigator.userAgent}`;
  }
  return `${String(error)}\n${navigator.userAgent}`;
}

interface BoundaryState {
  readonly error: unknown;
}

/** Last line of defence: a render error anywhere shows a way out instead of a blank page. */
export class ErrorBoundary extends React.Component<
  { readonly children: React.ReactNode },
  BoundaryState
> {
  override state: BoundaryState = { error: null };

  static getDerivedStateFromError(error: unknown): BoundaryState {
    return { error: error ?? new Error("Unknown error") };
  }

  override componentDidCatch(error: unknown, info: React.ErrorInfo): void {
    console.error("Uggla UI crashed", error, info.componentStack);
  }

  override render(): React.ReactNode {
    if (this.state.error !== null) {
      return <CrashScreen error={this.state.error} />;
    }
    return this.props.children;
  }
}
