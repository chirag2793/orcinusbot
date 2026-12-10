import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import type { PageSummary, PageView } from "../../api/types";
import { SafeMarkdown } from "../../components/SafeMarkdown";
import { Badge, Banner, Button, Card } from "../../components/ui";
import { formatExplicitTimestamp } from "../../i18n";
import { useOrcinusApp } from "../../state/sessionStore";

/** Reports and dashboards the bots have written, for anyone in the organisation to read. */
export function PagesView(): React.ReactElement {
  const { api } = useOrcinusApp();
  const intl = useIntl();
  const [pages, setPages] = React.useState<readonly PageSummary[] | null>(null);
  const [selectedId, setSelectedId] = React.useState<string | null>(null);
  const [open, setOpen] = React.useState<PageView | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [reload, setReload] = React.useState(0);

  React.useEffect(() => {
    let stopped = false;
    api
      .listPages()
      .then((next) => {
        if (!stopped) {
          setPages(next);
          setError(null);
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
  }, [api, reload]);

  React.useEffect(() => {
    if (selectedId === null) {
      setOpen(null);
      return;
    }
    let stopped = false;
    api
      .getPage(selectedId)
      .then((page) => {
        if (!stopped) {
          setOpen(page);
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
  }, [api, selectedId]);

  const remove = (id: string): void => {
    api
      .deletePage(id)
      .then(() => {
        setSelectedId(null);
        setReload((n) => n + 1);
      })
      .catch((err: unknown) => {
        setError(err instanceof Error ? err.message : String(err));
      });
  };

  return (
    <main className="stack" aria-labelledby="pages-title">
      <header className="stack">
        <h1 id="pages-title">
          <FormattedMessage id="pages.title" defaultMessage="Pages" />
        </h1>
        <p className="ui-card__description">
          <FormattedMessage
            id="pages.description"
            defaultMessage="Reports and summaries your bots keep up to date. Ask a bot to write one."
          />
        </p>
      </header>
      {error !== null ? (
        <Banner variant="danger" role="alert">
          {error}
        </Banner>
      ) : null}
      {pages !== null && pages.length === 0 ? (
        <p>
          <FormattedMessage
            id="pages.empty"
            defaultMessage="No pages yet. Try asking a bot to write a weekly report."
          />
        </p>
      ) : null}
      <div className="pages">
        <ul
          className="pages__list"
          aria-label={intl.formatMessage({ id: "pages.list", defaultMessage: "Pages" })}
        >
          {(pages ?? []).map((page) => (
            <li key={page.id}>
              <button
                type="button"
                className="pages__item"
                aria-current={page.id === selectedId ? "true" : undefined}
                onClick={() => {
                  setSelectedId(page.id);
                }}
              >
                <span className="pages__title">{page.title}</span>
                <small>
                  {page.bot_name} · v{page.version} ·{" "}
                  {formatExplicitTimestamp(page.updated_at, "UTC")}
                </small>
              </button>
            </li>
          ))}
        </ul>
        {open ? (
          <Card className="pages__reader">
            <div className="pages__head">
              <h2>{open.title}</h2>
              {open.tainted ? (
                <Badge variant="taint">
                  <FormattedMessage
                    id="pages.tainted"
                    defaultMessage="Written after reading untrusted content"
                  />
                </Badge>
              ) : null}
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  remove(open.id);
                }}
              >
                <FormattedMessage id="pages.delete" defaultMessage="Delete" />
              </Button>
            </div>
            <SafeMarkdown content={open.content} />
          </Card>
        ) : null}
      </div>
    </main>
  );
}
