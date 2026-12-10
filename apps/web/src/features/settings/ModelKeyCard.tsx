import * as React from "react";
import { Eye, EyeOff, KeyRound } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { ApiError } from "../../api/client";
import type { ModelSettingsView } from "../../api/types";
import { Badge, Banner, Button, Card, Input, Select } from "../../components/ui";
import { useUgglaApp } from "../../state/sessionStore";

const LABELS: Record<string, string> = {
  anthropic: "Anthropic (Claude)",
  openai: "OpenAI",
  gemini: "Google Gemini",
  deepseek: "DeepSeek",
  nvidia: "NVIDIA (build.nvidia.com)",
  "openai-compat": "Other (OpenAI-compatible)",
};

const KEY_LINKS: Record<string, string> = {
  anthropic: "console.anthropic.com",
  openai: "platform.openai.com/api-keys",
  gemini: "aistudio.google.com/apikey",
  deepseek: "platform.deepseek.com/api_keys",
  nvidia: "build.nvidia.com",
};

export interface ModelKeyCardProps {
  /** Told after the provider or key changes, so the model list can be asked for again. */
  readonly onChanged?: () => void;
}

/** Where the person gives Uggla their model provider and key. The key is kept sealed on
 * this computer and is never shown again, only its last four characters. */
export function ModelKeyCard({ onChanged }: ModelKeyCardProps): React.ReactElement | null {
  const intl = useIntl();
  const { api } = useUgglaApp();
  const [view, setView] = React.useState<ModelSettingsView | null>(null);
  const [hidden, setHidden] = React.useState(false);
  const [provider, setProvider] = React.useState("anthropic");
  const [baseUrl, setBaseUrl] = React.useState("");
  const [key, setKey] = React.useState("");
  const [reveal, setReveal] = React.useState(false);
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [outcome, setOutcome] = React.useState<{ ok: boolean; text: string } | null>(null);

  const adopt = React.useCallback((next: ModelSettingsView) => {
    setView(next);
    if (next.provider !== null) {
      setProvider(next.provider);
    }
    setBaseUrl(next.base_url ?? "");
  }, []);

  React.useEffect(() => {
    let cancelled = false;
    api
      .getModelSettings()
      .then((next) => {
        if (!cancelled) {
          adopt(next);
        }
      })
      .catch(() => {
        // Servers that take the model from the environment have no such page.
        if (!cancelled) {
          setHidden(true);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api, adopt]);

  if (hidden) {
    return null;
  }

  const save = async (event: React.SyntheticEvent<HTMLFormElement>): Promise<void> => {
    event.preventDefault();
    setBusy(true);
    setError(null);
    setOutcome(null);
    try {
      const result = await api.saveModelSettings({
        provider,
        api_key: key,
        base_url: baseUrl.trim() === "" ? null : baseUrl.trim(),
      });
      adopt(result.settings);
      setKey("");
      if (result.verified === false) {
        setOutcome({
          ok: false,
          text:
            result.detail ??
            intl.formatMessage({
              id: "settings.keyRejected",
              defaultMessage: "The provider did not accept this key.",
            }),
        });
      } else {
        setOutcome({
          ok: true,
          text: intl.formatMessage({
            id: "settings.keySaved",
            defaultMessage: "Saved. Your bots use it from their next message.",
          }),
        });
      }
      onChanged?.();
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

  const forget = async (): Promise<void> => {
    setBusy(true);
    setError(null);
    setOutcome(null);
    try {
      adopt(await api.clearModelSettings());
      onChanged?.();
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

  const providers = view?.providers ?? Object.keys(LABELS);
  const link = KEY_LINKS[provider];
  const saved = view?.source === "saved";
  return (
    <Card
      title={intl.formatMessage({
        id: "settings.keyTitle",
        defaultMessage: "Model provider and key",
      })}
      description={intl.formatMessage({
        id: "settings.keyDescription",
        defaultMessage:
          "Your bots think with this. The key is stored encrypted on this computer and never shown again.",
      })}
      headerActions={
        view === null ? null : view.has_key ? (
          <Badge variant="success">
            <FormattedMessage
              id="settings.keyOn"
              defaultMessage="Key saved {hint}"
              values={{ hint: view.key_hint ?? "" }}
            />
          </Badge>
        ) : (
          <Badge variant="warning">
            <FormattedMessage id="settings.keyOff" defaultMessage="No key yet" />
          </Badge>
        )
      }
    >
      <form
        className="stack"
        noValidate
        onSubmit={(event) => {
          void save(event);
        }}
      >
        {view?.source === "environment" ? (
          <Banner variant="info" role="status">
            <FormattedMessage
              id="settings.keyFromEnvironment"
              defaultMessage="This server was started with a provider already chosen. Saving here replaces it."
            />
          </Banner>
        ) : null}
        {error !== null ? <Banner variant="danger" role="alert" title={error} /> : null}
        {outcome !== null ? (
          <Banner variant={outcome.ok ? "info" : "warning"} role="status" title={outcome.text} />
        ) : null}
        <Select
          label={intl.formatMessage({ id: "settings.keyProvider", defaultMessage: "Provider" })}
          value={provider}
          onValueChange={setProvider}
          options={providers.map((name) => ({ value: name, label: LABELS[name] ?? name }))}
        />
        {provider === "openai-compat" ? (
          <Input
            id="model-base-url"
            label={intl.formatMessage({
              id: "settings.keyBaseUrl",
              defaultMessage: "Server address",
            })}
            placeholder="https://your-server.example/v1"
            hint={intl.formatMessage({
              id: "settings.keyBaseUrlHint",
              defaultMessage: "For Ollama, LM Studio or any server that speaks the OpenAI API.",
            })}
            value={baseUrl}
            onChange={(event) => {
              setBaseUrl(event.target.value);
            }}
          />
        ) : null}
        <div className="login__field">
          <Input
            id="model-api-key"
            name="api_key"
            type={reveal ? "text" : "password"}
            autoComplete="off"
            label={intl.formatMessage({ id: "settings.keyLabel", defaultMessage: "API key" })}
            placeholder={
              saved && view.has_key
                ? intl.formatMessage({
                    id: "settings.keyKeep",
                    defaultMessage: "Leave empty to keep the saved key",
                  })
                : "sk-..."
            }
            hint={
              link !== undefined
                ? intl.formatMessage(
                    { id: "settings.keyWhere", defaultMessage: "Get one at {where}." },
                    { where: link },
                  )
                : intl.formatMessage({
                    id: "settings.keyOptional",
                    defaultMessage: "Local servers often need no key.",
                  })
            }
            value={key}
            onChange={(event) => {
              setKey(event.target.value);
            }}
          />
          <button
            type="button"
            className="login__reveal"
            aria-pressed={reveal}
            aria-label={intl.formatMessage({
              id: "auth.revealToken",
              defaultMessage: "Show what I typed",
            })}
            onClick={() => {
              setReveal((prev) => !prev);
            }}
          >
            {reveal ? (
              <EyeOff size={16} aria-hidden="true" />
            ) : (
              <Eye size={16} aria-hidden="true" />
            )}
          </button>
        </div>
        <div className="cluster">
          <Button type="submit" variant="primary" disabled={busy}>
            <KeyRound size={16} aria-hidden="true" />
            {busy ? (
              <FormattedMessage id="settings.keySaving" defaultMessage="Checking..." />
            ) : (
              <FormattedMessage id="settings.keySave" defaultMessage="Save and check" />
            )}
          </Button>
          {saved ? (
            <Button
              variant="ghost"
              disabled={busy}
              onClick={() => {
                void forget();
              }}
            >
              <FormattedMessage id="settings.keyForget" defaultMessage="Forget this key" />
            </Button>
          ) : null}
        </div>
      </form>
    </Card>
  );
}
