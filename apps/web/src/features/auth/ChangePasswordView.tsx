import * as React from "react";
import { ArrowRight, CheckCircle2 } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { ApiError } from "../../api/client";
import { Banner, Button, Input } from "../../components/ui";
import { useUgglaApp } from "../../state/sessionStore";

/** Changes the owner's password, from the account page. */
export function ChangePasswordForm({
  onDone,
}: {
  readonly onDone?: () => void;
}): React.ReactElement {
  const intl = useIntl();
  const { api, setSession } = useUgglaApp();
  const [current, setCurrent] = React.useState("");
  const [next, setNext] = React.useState("");
  const [again, setAgain] = React.useState("");
  const [error, setError] = React.useState<string | null>(null);
  const [busy, setBusy] = React.useState(false);
  const [saved, setSaved] = React.useState(false);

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
    setSaved(false);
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
      setSaved(true);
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
      {saved ? (
        <p className="signin__saved" role="status">
          <CheckCircle2 size={16} aria-hidden="true" />
          <FormattedMessage id="auth.passwordSaved" defaultMessage="New password saved." />
        </p>
      ) : null}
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
            <FormattedMessage id="auth.saveNewPassword" defaultMessage="Save new password" />
            <ArrowRight size={16} aria-hidden="true" />
          </>
        )}
      </Button>
    </form>
  );
}
