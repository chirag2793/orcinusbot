import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import type { BotRecord } from "../../api/types";
import { Banner } from "../../components/ui";
import { useUgglaApp } from "../../state/sessionStore";

export interface BotPickerProps {
  readonly selectedId: string | null;
  readonly onSelect: (bot: BotRecord) => void;
}

/** A list of the organisation's bots to choose from. A list of buttons, not a native select,
 *  so it follows the app's light and dark themes. The first bot is chosen when none is. */
export function BotPicker({ selectedId, onSelect }: BotPickerProps): React.ReactElement {
  const { api } = useUgglaApp();
  const intl = useIntl();
  const [bots, setBots] = React.useState<readonly BotRecord[] | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const onSelectRef = React.useRef(onSelect);
  onSelectRef.current = onSelect;

  React.useEffect(() => {
    let stopped = false;
    api
      .listBots()
      .then((next) => {
        if (stopped) {
          return;
        }
        setBots(next);
        const first = next[0];
        if (selectedId === null && first !== undefined) {
          onSelectRef.current(first);
        }
      })
      .catch((err: unknown) => {
        if (!stopped) {
          setError(err instanceof Error ? err.message : String(err));
        }
      });
    return () => {
      stopped = true;
    };
    // The list is loaded once; choosing a bot must not reload it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  if (error !== null) {
    return (
      <Banner variant="danger" role="alert">
        {error}
      </Banner>
    );
  }
  if (bots !== null && bots.length === 0) {
    return (
      <p>
        <FormattedMessage id="botPicker.empty" defaultMessage="Create a bot first." />
      </p>
    );
  }
  return (
    <ul
      className="pages__list"
      aria-label={intl.formatMessage({ id: "botPicker.label", defaultMessage: "Bots" })}
    >
      {(bots ?? []).map((bot) => (
        <li key={bot.id}>
          <button
            type="button"
            className="pages__item"
            aria-current={bot.id === selectedId ? "true" : undefined}
            onClick={() => {
              // Choosing the bot already shown changes nothing. Callers clear their data
              // when the bot changes, and the same id would never load it again.
              if (bot.id !== selectedId) {
                onSelect(bot);
              }
            }}
          >
            <span className="pages__title">{bot.name}</span>
          </button>
        </li>
      ))}
    </ul>
  );
}
