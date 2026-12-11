import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import type { BotRecord, BotSkill, SkillProposal, SkillSummary } from "../../api/types";
import { Badge, Banner, Button, Card } from "../../components/ui";
import { formatExplicitTimestamp } from "../../i18n";
import { useUgglaApp } from "../../state/sessionStore";
import { BotPicker } from "../memory/BotPicker";

function describe(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

interface Loaded {
  readonly library: readonly SkillSummary[];
  readonly allowed: readonly BotSkill[];
  readonly proposals: readonly SkillProposal[];
}

/** The skills a bot can use, the library they come from, and the ones a bot learned by being
 *  shown a task, which only take effect once a person approves them. */
export function SkillsView({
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
  const [loaded, setLoaded] = React.useState<Loaded | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [reload, setReload] = React.useState(0);

  const botId = bot?.id ?? null;
  React.useEffect(() => {
    if (botId === null) {
      return;
    }
    let stopped = false;
    Promise.all([api.listSkills(), api.listBotSkills(botId), api.listSkillProposals()])
      .then(([library, allowed, proposals]) => {
        if (!stopped) {
          setLoaded({ library, allowed, proposals: proposals.filter((p) => p.bot_id === botId) });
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

  const act = (work: Promise<unknown>): void => {
    work
      .then(() => {
        setReload((n) => n + 1);
      })
      .catch((err: unknown) => {
        setError(describe(err));
      });
  };

  const allowedIds = new Set((loaded?.allowed ?? []).map((a) => a.skill_id));

  return (
    <Root className="stack" aria-labelledby="skills-title">
      <header className="stack">
        <Heading id="skills-title">
          <FormattedMessage id="skills.title" defaultMessage="Skills" />
        </Heading>
        <p className="ui-card__description">
          <FormattedMessage
            id="skills.description"
            defaultMessage="Reusable know-how a bot can follow. A skill never gives a bot new tools or secrets, and a new version only applies when you choose it."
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
              setLoaded(null);
              setPicked(next);
            }}
          />
        )}
        {bot !== null && loaded !== null ? (
          <div className="stack">
            {loaded.proposals.length > 0 ? (
              <section className="stack" aria-label="Learned">
                <h2>
                  <FormattedMessage
                    id="skills.proposalsTitle"
                    defaultMessage="Learned by watching, needs your approval"
                  />
                </h2>
                <ul className="stack">
                  {loaded.proposals.map((p) => (
                    <li key={p.id}>
                      <Card>
                        <div className="stack">
                          <strong>{p.bundle?.manifest?.name ?? p.kind}</strong>
                          {p.bundle?.manifest?.description ? (
                            <p>{p.bundle.manifest.description}</p>
                          ) : null}
                          {p.bundle?.instructions ? (
                            <pre className="skills__steps">{p.bundle.instructions}</pre>
                          ) : null}
                          <small>
                            {formatExplicitTimestamp(p.created_at, "UTC")}{" "}
                            {p.tainted ? (
                              <Badge variant="taint">
                                <FormattedMessage
                                  id="skills.tainted"
                                  defaultMessage="Recorded from page content, review the steps"
                                />
                              </Badge>
                            ) : null}
                          </small>
                          <div>
                            <Button
                              size="sm"
                              onClick={() => {
                                act(api.decideSkillProposal(p.id, true));
                              }}
                            >
                              <FormattedMessage id="skills.approve" defaultMessage="Approve" />
                            </Button>{" "}
                            <Button
                              size="sm"
                              variant="ghost"
                              onClick={() => {
                                act(api.decideSkillProposal(p.id, false));
                              }}
                            >
                              <FormattedMessage id="skills.reject" defaultMessage="Reject" />
                            </Button>
                          </div>
                        </div>
                      </Card>
                    </li>
                  ))}
                </ul>
              </section>
            ) : null}
            <section className="stack" aria-label="Enabled">
              <h2>
                <FormattedMessage
                  id="skills.enabledTitle"
                  defaultMessage="{botName} can use"
                  values={{ botName: bot.name }}
                />
              </h2>
              {loaded.allowed.length === 0 ? (
                <p>
                  <FormattedMessage
                    id="skills.noneEnabled"
                    defaultMessage="No skills yet. Allow one from the library below."
                  />
                </p>
              ) : (
                <ul className="stack">
                  {loaded.allowed.map((a) => {
                    const skill = loaded.library.find((s) => s.id === a.skill_id);
                    const version = skill?.versions.find((v) => v.id === a.version_id);
                    return (
                      <li key={a.skill_id}>
                        <Card>
                          <div className="stack">
                            <strong>{a.name ?? a.skill_id}</strong>
                            <small>
                              {version !== undefined
                                ? intl.formatMessage(
                                    { id: "skills.pinned", defaultMessage: "Version {n}" },
                                    { n: version.version },
                                  )
                                : null}
                            </small>
                            <div>
                              <Button
                                size="sm"
                                variant="ghost"
                                onClick={() => {
                                  act(api.revokeBotSkill(bot.id, a.skill_id));
                                }}
                              >
                                <FormattedMessage id="skills.remove" defaultMessage="Remove" />
                              </Button>
                            </div>
                          </div>
                        </Card>
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>
            <section className="stack" aria-label="Library">
              <h2>
                <FormattedMessage id="skills.libraryTitle" defaultMessage="Skill library" />
              </h2>
              {loaded.library.length === 0 ? (
                <p>
                  <FormattedMessage
                    id="skills.libraryEmpty"
                    defaultMessage="The library is empty. Show a bot how to do a task in Live View and the skill appears here once approved."
                  />
                </p>
              ) : (
                <ul className="stack">
                  {loaded.library.map((skill) => {
                    const latest = [...skill.versions].sort((a, b) => b.version - a.version)[0];
                    return (
                      <li key={skill.id}>
                        <Card>
                          <div className="stack">
                            <strong>{skill.name}</strong>
                            <small>
                              {intl.formatMessage(
                                {
                                  id: "skills.versions",
                                  defaultMessage:
                                    "{count, plural, one {# version} other {# versions}}",
                                },
                                { count: skill.versions.length },
                              )}
                            </small>
                            {latest !== undefined ? (
                              <div>
                                <Button
                                  size="sm"
                                  variant="secondary"
                                  onClick={() => {
                                    act(api.allowBotSkill(bot.id, skill.id, latest.id));
                                  }}
                                >
                                  {allowedIds.has(skill.id) ? (
                                    <FormattedMessage
                                      id="skills.update"
                                      defaultMessage="Use latest version (v{n})"
                                      values={{ n: latest.version }}
                                    />
                                  ) : (
                                    <FormattedMessage
                                      id="skills.allow"
                                      defaultMessage="Allow for {botName}"
                                      values={{ botName: bot.name }}
                                    />
                                  )}
                                </Button>
                              </div>
                            ) : null}
                          </div>
                        </Card>
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>
          </div>
        ) : null}
      </div>
    </Root>
  );
}
