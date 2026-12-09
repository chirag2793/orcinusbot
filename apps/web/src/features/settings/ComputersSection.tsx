import * as React from "react";
import { ChevronDown } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import type { BotRecord } from "../../api/types";
import { Badge, Banner, Card, Skeleton } from "../../components/ui";
import { useOrcinusApp } from "../../state/sessionStore";
import { BotAvatar } from "../chat/BotAvatar";
import { BlockedSites } from "../liveview/BlockedSites";
import { LocalBrowserControl } from "../liveview/LocalBrowserControl";

function modelOf(bot: BotRecord): string {
  const raw = bot.config["model"];
  return typeof raw === "string" ? raw : "";
}

/** Where the bots run: this computer, the bots on it, and what each may reach. */
export function ComputersSection(): React.ReactElement {
  const intl = useIntl();
  const { api } = useOrcinusApp();
  const [bots, setBots] = React.useState<readonly BotRecord[] | null>(null);
  const [failed, setFailed] = React.useState(false);

  React.useEffect(() => {
    let stopped = false;
    api
      .listBots()
      .then((next) => {
        if (!stopped) {
          setBots(next);
        }
      })
      .catch(() => {
        if (!stopped) {
          setFailed(true);
        }
      });
    return () => {
      stopped = true;
    };
  }, [api]);

  return (
    <div className="stack">
      <Card
        title={intl.formatMessage({
          id: "settings.computerTitle",
          defaultMessage: "This computer",
        })}
        description={intl.formatMessage({
          id: "settings.computerDescription",
          defaultMessage: "Where your bots run their commands, files and browser.",
        })}
        headerActions={
          failed ? (
            <Badge variant="danger">
              <FormattedMessage id="settings.computerOffline" defaultMessage="Not reachable" />
            </Badge>
          ) : bots !== null ? (
            <Badge variant="success">
              <FormattedMessage id="settings.computerReady" defaultMessage="Ready" />
            </Badge>
          ) : undefined
        }
      >
        {failed ? (
          <Banner variant="danger" role="alert">
            <FormattedMessage
              id="settings.computerLoadFailed"
              defaultMessage="Could not load the bots on this computer."
            />
          </Banner>
        ) : null}
        <h3 className="settings__subhead">
          <FormattedMessage id="settings.agents" defaultMessage="Bots" />
          {bots !== null ? <span className="settings__count">{bots.length}</span> : null}
        </h3>
        {bots === null && !failed ? (
          <div className="settings__chips" role="status">
            <span className="sr-only">
              <FormattedMessage id="common.loading" defaultMessage="Loading..." />
            </span>
            <Skeleton width="10rem" height="3rem" />
            <Skeleton width="10rem" height="3rem" />
          </div>
        ) : null}
        <ul className="settings__chips">
          {(bots ?? []).map((bot) => (
            <li key={bot.id} className="settings__chip">
              <BotAvatar name={bot.name} config={bot.config} size={28} />
              <span>
                <strong>{bot.name}</strong>
                <small>{modelOf(bot)}</small>
              </span>
            </li>
          ))}
        </ul>
      </Card>

      {(bots ?? []).length > 0 ? (
        <Card
          title={intl.formatMessage({
            id: "settings.browserAccessTitle",
            defaultMessage: "Browser and sites",
          })}
          description={intl.formatMessage({
            id: "settings.browserAccessDescription",
            defaultMessage:
              "Let a bot use your own browser for a while, and block sites it must not visit.",
          })}
        >
          {(bots ?? []).map((bot) => (
            <details key={bot.id} className="settings__disclosure">
              <summary>
                <BotAvatar name={bot.name} config={bot.config} size={24} />
                <strong>{bot.name}</strong>
                <ChevronDown size={14} aria-hidden="true" />
              </summary>
              <div className="stack">
                <LocalBrowserControl botId={bot.id} />
                <BlockedSites botId={bot.id} />
              </div>
            </details>
          ))}
        </Card>
      ) : null}
    </div>
  );
}
