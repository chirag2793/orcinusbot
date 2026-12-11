import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import type {
  Artifact,
  ArtifactKind,
  ArtifactPreview,
  ArtifactVersion,
  BotRecord,
} from "../../api/types";
import {
  Archive,
  Code2,
  File as FileIcon,
  FileText,
  Files,
  Image as ImageIcon,
  Presentation,
  Sheet,
  X,
  type LucideIcon,
} from "lucide-react";
import { EmptyState } from "../../components/EmptyState";
import { Badge, Banner, Button, Input } from "../../components/ui";
import { formatExplicitTimestamp } from "../../i18n";
import { useUgglaApp } from "../../state/sessionStore";
import { BotPicker } from "../memory/BotPicker";
import { SharedFolders } from "./SharedFolders";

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

const KIND_ICONS: Readonly<Record<ArtifactKind, LucideIcon>> = {
  document: FileText,
  spreadsheet: Sheet,
  presentation: Presentation,
  pdf: FileText,
  markdown: FileText,
  image: ImageIcon,
  text: FileText,
  code: Code2,
  archive: Archive,
  other: FileIcon,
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
  const [kind, setKind] = React.useState<ArtifactKind | "all">("all");
  const [layout, setLayout] = React.useState<"grid" | "list">("grid");
  const [query, setQuery] = React.useState("");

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

  const needle = query.trim().toLowerCase();
  const kindsPresent = KIND_ORDER.filter((k) => (files ?? []).some((f) => f.kind === k));
  const shown = [...(files ?? [])]
    .filter(
      (f) =>
        (kind === "all" || f.kind === kind) &&
        (needle === "" || f.name.toLowerCase().includes(needle)),
    )
    .sort((a, b) => b.modified_at.localeCompare(a.modified_at));

  const fileItem = (file: Artifact): React.ReactElement => {
    const Icon = KIND_ICONS[file.kind];
    return (
      <li key={file.path}>
        <button
          type="button"
          className="work-card work-card--button"
          aria-current={file.path === selectedPath ? "true" : undefined}
          onClick={() => {
            setSelected(file);
          }}
        >
          <span className="file-card">
            <span className="file-card__icon" aria-hidden="true">
              <Icon size={20} />
            </span>
            <span className="file-card__text">
              <span className="work-card__title">{file.path}</span>
              <span className="work-card__meta">
                {formatSize(file.size)} · {formatExplicitTimestamp(file.modified_at, "UTC")}
              </span>
            </span>
          </span>
        </button>
      </li>
    );
  };

  return (
    <Root className="work-page" aria-labelledby="files-title">
      <header className="work-page__head">
        <div className="work-page__intro">
          <Heading id="files-title">
            <FormattedMessage id="files.title" defaultMessage="Files" />
          </Heading>
          <p>
            <FormattedMessage
              id="files.description"
              defaultMessage="What each bot has made. Download anything, read text in place, and put back an earlier version of a file."
            />
          </p>
        </div>
        {fixedBot ? null : (
          <BotPicker
            selectedId={botId}
            onSelect={(next) => {
              setFiles(null);
              setSelected(null);
              setKind("all");
              setPicked(next);
            }}
          />
        )}
      </header>
      {error !== null ? (
        <Banner variant="danger" role="alert">
          {error}
        </Banner>
      ) : null}
      {files !== null && files.length === 0 && bot !== null ? (
        <EmptyState
          bot={bot}
          icon={Files}
          title={intl.formatMessage({ id: "files.emptyTitle", defaultMessage: "No files yet" })}
        >
          <FormattedMessage
            id="files.emptyText"
            defaultMessage="Ask {botName} to write a report or a spreadsheet, and it shows up here."
            values={{ botName: bot.name }}
          />
        </EmptyState>
      ) : null}
      {files !== null && files.length > 0 ? (
        <div className="files-layout" data-open={selected !== null ? "true" : "false"}>
          <div className="work-page__section">
            <div className="work-page__tools">
              <ul className="chip-row" aria-label="Type">
                <li>
                  <button
                    type="button"
                    className="chip"
                    aria-pressed={kind === "all"}
                    onClick={() => {
                      setKind("all");
                    }}
                  >
                    <FormattedMessage id="files.kindAll" defaultMessage="All files" />
                  </button>
                </li>
                {kindsPresent.map((k) => (
                  <li key={k}>
                    <button
                      type="button"
                      className="chip"
                      aria-pressed={kind === k}
                      onClick={() => {
                        setKind(k);
                      }}
                    >
                      <FormattedMessage {...KIND_LABELS[k]} />
                    </button>
                  </li>
                ))}
              </ul>
              <Input
                className="work-search"
                type="search"
                hideLabel
                label={intl.formatMessage({ id: "files.search", defaultMessage: "Search files" })}
                placeholder={intl.formatMessage({
                  id: "files.searchPlaceholder",
                  defaultMessage: "Search files",
                })}
                value={query}
                onChange={(event) => {
                  setQuery(event.target.value);
                }}
              />
              <ul className="chip-row" aria-label="Layout">
                {(["grid", "list"] as const).map((mode) => (
                  <li key={mode}>
                    <button
                      type="button"
                      className="chip"
                      aria-pressed={layout === mode}
                      onClick={() => {
                        setLayout(mode);
                      }}
                    >
                      {mode === "grid" ? (
                        <FormattedMessage id="files.layoutGrid" defaultMessage="Grid" />
                      ) : (
                        <FormattedMessage id="files.layoutList" defaultMessage="List" />
                      )}
                    </button>
                  </li>
                ))}
              </ul>
            </div>
            {shown.length === 0 ? (
              <p>
                <FormattedMessage id="files.noMatch" defaultMessage="No files match." />
              </p>
            ) : (
              <ul className={layout === "grid" ? "card-grid" : "file-list"}>
                {shown.map(fileItem)}
              </ul>
            )}
          </div>
          {selected !== null && bot !== null ? (
            <aside
              className="file-panel"
              aria-label={intl.formatMessage(
                { id: "files.panelLabel", defaultMessage: "{name}" },
                { name: selected.name },
              )}
            >
              <div className="file-panel__head">
                <h2>{selected.name}</h2>
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label={intl.formatMessage({ id: "files.close", defaultMessage: "Close" })}
                  onClick={() => {
                    setSelected(null);
                  }}
                >
                  <X size={16} aria-hidden="true" />
                </Button>
              </div>
              <div className="work-card__meta">
                {formatSize(selected.size)} · {formatExplicitTimestamp(selected.modified_at, "UTC")}
              </div>
              <div>
                <Button asChild size="sm" variant="secondary">
                  <a href={api.artifactDownloadUrl(bot.id, selected.path)} download={selected.name}>
                    <FormattedMessage id="files.download" defaultMessage="Download" />
                  </a>
                </Button>
              </div>
              {preview !== null ? (
                <>
                  <pre className="file-panel__preview">{preview.text}</pre>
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
                  <ul className="timeline">
                    {versions.map((v) => (
                      <li key={v.id}>
                        <span>
                          {formatExplicitTimestamp(v.saved_at, "UTC")} ·{" "}
                          {v.existed ? (
                            formatSize(v.size)
                          ) : (
                            <FormattedMessage
                              id="files.created"
                              defaultMessage="Before the file existed"
                            />
                          )}
                        </span>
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
            </aside>
          ) : null}
        </div>
      ) : null}
      {bot !== null ? <SharedFolders botId={bot.id} /> : null}
    </Root>
  );
}
