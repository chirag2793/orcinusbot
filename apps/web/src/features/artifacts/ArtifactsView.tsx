import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import type {
  Artifact,
  ArtifactKind,
  ArtifactPreview,
  ArtifactVersion,
  BotRecord,
} from "../../api/types";
import { Badge, Banner, Button, Card } from "../../components/ui";
import { formatExplicitTimestamp } from "../../i18n";
import { useUgglaApp } from "../../state/sessionStore";
import { BotPicker } from "../memory/BotPicker";

const KIND_ORDER: readonly ArtifactKind[] = [
  "document",
  "spreadsheet",
  "presentation",
  "pdf",
  "markdown",
  "image",
  "text",
  "code",
  "archive",
  "other",
];

const KIND_LABELS: Readonly<Record<ArtifactKind, { id: string; defaultMessage: string }>> = {
  document: { id: "files.kind.document", defaultMessage: "Documents" },
  spreadsheet: { id: "files.kind.spreadsheet", defaultMessage: "Spreadsheets" },
  presentation: { id: "files.kind.presentation", defaultMessage: "Presentations" },
  pdf: { id: "files.kind.pdf", defaultMessage: "PDFs" },
  markdown: { id: "files.kind.markdown", defaultMessage: "Notes and reports" },
  image: { id: "files.kind.image", defaultMessage: "Images" },
  text: { id: "files.kind.text", defaultMessage: "Text and data" },
  code: { id: "files.kind.code", defaultMessage: "Code" },
  archive: { id: "files.kind.archive", defaultMessage: "Archives" },
  other: { id: "files.kind.other", defaultMessage: "Other files" },
};

function describe(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

function formatSize(bytes: number): string {
  if (bytes < 1024) {
    return `${String(bytes)} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/** What each bot has produced: its files by kind, a preview of text, a download, and earlier
 *  versions that can be put back. */
export function ArtifactsView({
  bot: fixedBot,
}: {
  /** Set when the view sits inside one bot's own panel: that bot is used and no picker shows. */
  readonly bot?: BotRecord | undefined;
} = {}): React.ReactElement {
  const { api } = useUgglaApp();
  const intl = useIntl();
  const [picked, setPicked] = React.useState<BotRecord | null>(null);
  const bot = fixedBot ?? picked;
  const Root = fixedBot ? "section" : "main";
  const Heading = fixedBot ? "h3" : "h1";
  const [files, setFiles] = React.useState<readonly Artifact[] | null>(null);
  const [selected, setSelected] = React.useState<Artifact | null>(null);
  const [preview, setPreview] = React.useState<ArtifactPreview | null>(null);
  const [versions, setVersions] = React.useState<readonly ArtifactVersion[]>([]);
  const [error, setError] = React.useState<string | null>(null);
  const [reload, setReload] = React.useState(0);

  const botId = bot?.id ?? null;
  React.useEffect(() => {
    if (botId === null) {
      return;
    }
    let stopped = false;
    api
      .listArtifacts(botId)
      .then((next) => {
        if (!stopped) {
          setFiles(next);
          setError(null);
        }
      })
      .catch((err: unknown) => {
        if (!stopped) {
          setError(describe(err));
        }
      });
    return () => {
      stopped = true;
    };
  }, [api, botId, reload]);

  const selectedPath = selected?.path ?? null;
  const selectedPreviewable = selected?.previewable === true && selected.kind !== "image";
  React.useEffect(() => {
    setPreview(null);
    setVersions([]);
    if (botId === null || selectedPath === null) {
      return;
    }
    let stopped = false;
    if (selectedPreviewable) {
      api
        .previewArtifact(botId, selectedPath)
        .then((next) => {
          if (!stopped) {
            setPreview(next);
          }
        })
        .catch((err: unknown) => {
          if (!stopped) {
            setError(describe(err));
          }
        });
    }
    api
      .artifactHistory(botId, selectedPath)
      .then((next) => {
        if (!stopped) {
          setVersions(next);
        }
      })
      .catch(() => {
        // No earlier versions on this server.
      });
    return () => {
      stopped = true;
    };
  }, [api, botId, selectedPath, selectedPreviewable, reload]);

  const restore = (versionId: string): void => {
    if (botId === null) {
      return;
    }
    api
      .restoreArtifactVersion(botId, versionId)
      .then(() => {
        setReload((n) => n + 1);
      })
      .catch((err: unknown) => {
        setError(describe(err));
      });
  };

  const groups = KIND_ORDER.map((kind) => ({
    kind,
    items: (files ?? []).filter((f) => f.kind === kind),
  })).filter((g) => g.items.length > 0);

  return (
    <Root className="stack" aria-labelledby="files-title">
      <header className="stack">
        <Heading id="files-title">
          <FormattedMessage id="files.title" defaultMessage="Files" />
        </Heading>
        <p className="ui-card__description">
          <FormattedMessage
            id="files.description"
            defaultMessage="What each bot has made. Download anything, read text in place, and put back an earlier version of a file."
          />
        </p>
      </header>
      {error !== null ? (
        <Banner variant="danger" role="alert">
          {error}
        </Banner>
      ) : null}
      <div className={fixedBot ? "stack" : "pages"}>
        {fixedBot ? null : (
          <BotPicker
            selectedId={botId}
            onSelect={(next) => {
              setFiles(null);
              setSelected(null);
              setPicked(next);
            }}
          />
        )}
        <div className="stack">
          {files !== null && files.length === 0 ? (
            <p>
              <FormattedMessage
                id="files.empty"
                defaultMessage="No files yet. Ask the bot to write a report or a spreadsheet."
              />
            </p>
          ) : null}
          {groups.map((group) => (
            <section key={group.kind} className="stack" aria-label={group.kind}>
              <h2>
                <FormattedMessage {...KIND_LABELS[group.kind]} />
              </h2>
              <ul className="pages__list">
                {group.items.map((file) => (
                  <li key={file.path}>
                    <button
                      type="button"
                      className="pages__item"
                      aria-current={file.path === selectedPath ? "true" : undefined}
                      onClick={() => {
                        setSelected(file);
                      }}
                    >
                      <span className="pages__title">{file.path}</span>
                      <small>
                        {formatSize(file.size)} · {formatExplicitTimestamp(file.modified_at, "UTC")}
                      </small>
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          ))}
          {selected !== null && bot !== null ? (
            <Card title={selected.name}>
              <div className="stack">
                <div>
                  <Button asChild size="sm" variant="secondary">
                    <a
                      href={api.artifactDownloadUrl(bot.id, selected.path)}
                      download={selected.name}
                    >
                      <FormattedMessage id="files.download" defaultMessage="Download" />
                    </a>
                  </Button>
                </div>
                {preview !== null ? (
                  <>
                    <pre className="skills__steps">{preview.text}</pre>
                    {preview.truncated ? (
                      <Badge variant="neutral">
                        <FormattedMessage
                          id="files.truncated"
                          defaultMessage="Only the start is shown. Download the file for the rest."
                        />
                      </Badge>
                    ) : null}
                  </>
                ) : null}
                {selected.kind === "image" ? (
                  <img
                    src={api.artifactDownloadUrl(bot.id, selected.path)}
                    alt={intl.formatMessage(
                      { id: "files.imageAlt", defaultMessage: "Preview of {name}" },
                      { name: selected.name },
                    )}
                    className="files__image"
                  />
                ) : null}
                {versions.length > 0 ? (
                  <section className="stack" aria-label="Versions">
                    <h3>
                      <FormattedMessage id="files.versions" defaultMessage="Earlier versions" />
                    </h3>
                    <ul className="stack">
                      {versions.map((v) => (
                        <li key={v.id}>
                          {formatExplicitTimestamp(v.saved_at, "UTC")} ·{" "}
                          {v.existed ? formatSize(v.size) : null}
                          {!v.existed ? (
                            <FormattedMessage
                              id="files.created"
                              defaultMessage="Before the file existed"
                            />
                          ) : null}{" "}
                          <Button
                            size="sm"
                            variant="secondary"
                            onClick={() => {
                              restore(v.id);
                            }}
                          >
                            <FormattedMessage id="files.restore" defaultMessage="Restore" />
                          </Button>
                        </li>
                      ))}
                    </ul>
                  </section>
                ) : null}
              </div>
            </Card>
          ) : null}
        </div>
      </div>
    </Root>
  );
}
