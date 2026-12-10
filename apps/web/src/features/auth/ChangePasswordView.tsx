import * as React from "react";
import { ArrowRight, ShieldCheck } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { ApiError } from "../../api/client";
import { BrandMark } from "../../components/BrandMark";
import { Banner, Button, Input } from "../../components/ui";
import { useOrcinusApp } from "../../state/sessionStore";

/** Shown instead of the app until the starting password has been replaced. */
export function ChangePasswordView(): React.ReactElement {
  return (
    <div className="login login--single">
      <section className="login__panel">
        <div className="login__brand">
          <BrandMark size={32} />
          <span>OrcinusBot</span>
        </div>
        <h1 className="login__title">
          <ShieldCheck size={20} aria-hidden="true" />
          <FormattedMessage id="auth.changePasswordTitle" defaultMessage="Choose a new password" />
        </h1>
        <p className="login__lede">
          <FormattedMessage
            id="auth.changePasswordLede"
            defaultMessage="You signed in with the starting password. Pick your own before you continue: at least 10 characters."
          />
        </p>
        <ChangePasswordForm />
      </section>
    </div>
  );
}

export function ChangePasswordForm({
  onDone,
}: {
  readonly onDone?: () => void;
}): React.ReactElement {
  const intl = useIntl();
  const { api, setSession } = useOrcinusApp();
  const [current, setCurrent] = React.useState("");
  const [next, setNext] = React.useState("");
  const [again, setAgain] = React.useState("");
  const [error, setError] = React.useState<string | null>(null);
  const [busy, setBusy] = React.useState(false);

  const submit = async (event: React.SyntheticEvent<HTMLFormElement>): Promise<void> => {
    event.preventDefault();
    if (next !== again) {
      setError(
        intl.formatMessage({
          id: "auth.passwordsDiffer",
          defaultMessage: "The two new passwords are not the same.",
        }),
      );
      return;
    }
    setError(null);
    setBusy(true);
    try {
      const session = await api.changePassword({
        current_password: current,
        new_password: next,
      });
      setSession(session);
      setCurrent("");
      setNext("");
      setAgain("");
      onDone?.();
    } catch (err) {
      setError(
        err instanceof ApiError
          ? err.message
          : intl.formatMessage({ id: "error.genericDescription" }),
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <form
      className="stack"
      noValidate
      onSubmit={(event) => {
        void submit(event);
      }}
    >
      {error !== null ? <Banner variant="danger" role="alert" title={error} /> : null}
      <Input
        id="current-password"
        name="current_password"
        type="password"
        autoComplete="current-password"
        label={intl.formatMessage({
          id: "auth.currentPassword",
          defaultMessage: "Current password",
        })}
        value={current}
        required
        onChange={(event) => {
          setCurrent(event.target.value);
        }}
      />
      <Input
        id="new-password"
        name="new_password"
        type="password"
        autoComplete="new-password"
        label={intl.formatMessage({ id: "auth.newPassword", defaultMessage: "New password" })}
        value={next}
        required
        onChange={(event) => {
          setNext(event.target.value);
        }}
      />
      <Input
        id="repeat-password"
        name="repeat_password"
        type="password"
        autoComplete="new-password"
        label={intl.formatMessage({
          id: "auth.repeatPassword",
          defaultMessage: "Repeat the new password",
        })}
        value={again}
        required
        onChange={(event) => {
          setAgain(event.target.value);
        }}
      />
      <Button type="submit" variant="primary" disabled={busy}>
        {busy ? (
          <FormattedMessage id="auth.saving" defaultMessage="Saving..." />
        ) : (
          <>
            <FormattedMessage id="auth.saveNewPassword" defaultMessage="Save and continue" />
            <ArrowRight size={16} aria-hidden="true" />
          </>
        )}
      </Button>
    </form>
  );
}
