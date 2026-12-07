import * as React from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Plug, ShieldAlert } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import type {
  ConnectorGrantView,
  ConnectorInstallState,
  ConnectorListingView,
  ConnectorReviewStatus,
  ConnectorTrust,
} from "../../api/types";
import {
  Badge,
  type BadgeVariant,
  Banner,
  Button,
  Card,
  ConfirmDialog,
  type EnterprisePolicyLock,
  Input,
  PolicyLockIndicator,
  Select,
  type SelectOption,
} from "../../components/ui";
import { formatExplicitTimestamp } from "../../i18n";
import { useOrcinusApp } from "../../state/sessionStore";

interface TrackedConnectorGrant {
  readonly grant: ConnectorGrantView;
  readonly connectorId: string;
  readonly botName: string;
}

interface PendingConnectorRevocation {
  readonly connectorRecordId: string;
  readonly connectorId: string;
  readonly grantId: string;
  readonly botLabel: string;
}

function badgeVariantForTrust(trust: ConnectorTrust): BadgeVariant {
  return trust === "verified" ? "success" : "warning";
}

function badgeVariantForReviewStatus(status: ConnectorReviewStatus): BadgeVariant {
  switch (status) {
    case "verified":
      return "success";
    case "in_review":
      return "info";
    case "unreviewed":
      return "warning";
    case "rejected":
    case "revoked":
      return "danger";
  }
}

function badgeVariantForInstallState(state: ConnectorInstallState): BadgeVariant {
  switch (state) {
    case "connected":
      return "success";
    case "installed":
      return "info";
    case "needs_reauth":
      return "warning";
    case "disabled":
      return "neutral";
  }
}

export function ConnectorsView(): React.ReactElement {
  const { api, policyLock, timeZone } = useOrcinusApp();
  const intl = useIntl();

  const connectorsQuery = useQuery({
    queryKey: ["connectors", "catalog"],
    queryFn: () => api.listConnectors(),
  });

  const botsQuery = useQuery({
    queryKey: ["bots", "list"],
    queryFn: () => api.listBots(),
  });

  const [selectedBotByConnector, setSelectedBotByConnector] = React.useState<
    Readonly<Record<string, string>>
  >({});
  const [manualBotIdByConnector, setManualBotIdByConnector] = React.useState<
    Readonly<Record<string, string>>
  >({});
  const [trackedGrants, setTrackedGrants] = React.useState<readonly TrackedConnectorGrant[]>([]);
  const [pendingRevocation, setPendingRevocation] =
    React.useState<PendingConnectorRevocation | null>(null);
  const [statusBanner, setStatusBanner] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<string | null>(null);

  const requireVerifiedMarketplace = policyLock?.lock.require_verified_marketplace === true;

  const marketplaceLock: EnterprisePolicyLock = {
    policyId: "require_verified_marketplace",
    policyName: intl.formatMessage({
      id: "connectors.policyVerifiedOnlyName",
      defaultMessage: "Require verified marketplace",
    }),
    reason: intl.formatMessage({
      id: "connectors.policyVerifiedOnlyReason",
      defaultMessage:
        "Unverified connectors cannot be granted or enabled in the UI and are enforced server-side.",
    }),
  };

  const grantConnectorMutation = useMutation({
    mutationFn: (vars: { connector: ConnectorListingView; botId: string; botName: string }) =>
      api.grantConnector(vars.connector.id, {
        bot_id: vars.botId,
        tools_allowed: vars.connector.tools,
      }),
    onSuccess: (grant, vars) => {
      setActionError(null);
      setTrackedGrants((prev) => [
        {
          grant,
          connectorId: vars.connector.connector_id,
          botName: vars.botName,
        },
        ...prev,
      ]);
      setStatusBanner(
        intl.formatMessage(
          {
            id: "connectors.grantCreatedBanner",
            defaultMessage: "Granted {connectorId} to {botName} (grant ID: {grantId}).",
          },
          {
            connectorId: vars.connector.connector_id,
            botName: vars.botName,
            grantId: grant.id,
          },
        ),
      );
    },
    onError: (err: unknown) => {
      const msg = err instanceof Error ? err.message : "Failed to grant connector access.";
      setActionError(msg);
    },
  });

  const revokeGrantMutation = useMutation({
    mutationFn: (target: PendingConnectorRevocation) =>
      api.revokeConnectorGrant(target.connectorRecordId, target.grantId),
    onSuccess: (_data, target) => {
      setTrackedGrants((prev) => prev.filter((entry) => entry.grant.id !== target.grantId));
      setPendingRevocation(null);
      setActionError(null);
      setStatusBanner(
        intl.formatMessage(
          {
            id: "connectors.grantRevokedBanner",
            defaultMessage:
              "Connector grant revoked for {connectorId} ({botLabel}, grant ID: {grantId}).",
          },
          {
            connectorId: target.connectorId,
            botLabel: target.botLabel,
            grantId: target.grantId,
          },
        ),
      );
    },
    onError: (err: unknown) => {
      setPendingRevocation(null);
      const msg = err instanceof Error ? err.message : "Failed to revoke connector grant.";
      setActionError(msg);
    },
  });

  const bots = botsQuery.data ?? [];
  const botOptions: SelectOption[] = bots.map((bot) => ({
    value: bot.id,
    label: bot.name,
  }));

  const connectors = connectorsQuery.data ?? [];
  const loadError = connectorsQuery.error;

  return (
    <main className="stack" aria-labelledby="connectors-page-title">
      <header className="stack">
        <h1 id="connectors-page-title">
          <FormattedMessage id="connectors.title" defaultMessage="Connectors" />
        </h1>
        {requireVerifiedMarketplace ? (
          <Banner
            variant="warning"
            role="status"
            title={intl.formatMessage({
              id: "policy.lockedByOrg",
              defaultMessage: "Locked by organization policy",
            })}
          >
            <FormattedMessage
              id="connectors.policyLockServerBanner"
              defaultMessage="Unverified marketplace connectors are disabled by enterprise policy and enforced server-side."
            />
          </Banner>
        ) : null}
      </header>

      {statusBanner ? (
        <Banner variant="info" role="status">
          {statusBanner}
        </Banner>
      ) : null}

      {actionError ? (
        <Banner variant="danger" role="alert">
          {actionError}
        </Banner>
      ) : null}

      {loadError ? (
        <Banner
          variant="danger"
          role="alert"
          title={intl.formatMessage({
            id: "error.genericTitle",
            defaultMessage: "Something went wrong",
          })}
        >
          {loadError instanceof Error ? loadError.message : String(loadError)}
        </Banner>
      ) : null}

      <Card
        as="section"
        title={intl.formatMessage({
          id: "connectors.catalogTitle",
          defaultMessage: "Connector catalog",
        })}
      >
        {connectorsQuery.isLoading ? (
          <p>
            <FormattedMessage id="common.loading" defaultMessage="Loading..." />
          </p>
        ) : connectors.length === 0 ? (
          <p>
            <FormattedMessage
              id="connectors.emptyCatalog"
              defaultMessage="No connectors available in the catalog."
            />
          </p>
        ) : (
          <div className="stack">
            {connectors.map((connector) => {
              const isVerified = connector.trust === "verified";
              const isLockedByPolicy = requireVerifiedMarketplace && !isVerified;
              const selectedBotId =
                selectedBotByConnector[connector.id] ?? botOptions[0]?.value ?? "";
              const manualBotId = manualBotIdByConnector[connector.id] ?? "";
              const effectiveBotId = botOptions.length > 0 ? selectedBotId : manualBotId.trim();
              const matchedBot = bots.find((b) => b.id === effectiveBotId);

              return (
                <article key={connector.id} className="ui-card">
                  <div className="ui-card__header">
                    <div>
                      <h3 className="ui-card__title">{connector.connector_id}</h3>
                      <p className="ui-card__description">
                        <FormattedMessage
                          id="connectors.metadataSummary"
                          defaultMessage="Publisher: {publisher} • Version {version} • Visibility: {visibility} • Registered {createdAt}"
                          values={{
                            publisher: connector.publisher,
                            version: connector.version,
                            visibility: connector.visibility,
                            createdAt: formatExplicitTimestamp(
                              connector.created_at,
                              timeZone,
                              intl.locale,
                            ),
                          }}
                        />
                      </p>
                    </div>
                    <div className="cluster">
                      <Badge variant={badgeVariantForTrust(connector.trust)}>
                        {isVerified
                          ? intl.formatMessage({
                              id: "connectors.verifiedBadge",
                              defaultMessage: "Verified",
                            })
                          : intl.formatMessage({
                              id: "connectors.unverifiedBadge",
                              defaultMessage: "Unverified",
                            })}
                      </Badge>
                      {connector.visibility === "org" ? (
                        <Badge variant="info">
                          <FormattedMessage id="connectors.localBadge" defaultMessage="local" />
                        </Badge>
                      ) : null}
                      <Badge variant={badgeVariantForReviewStatus(connector.review_status)}>
                        {connector.review_status}
                      </Badge>
                      <Badge variant={badgeVariantForInstallState(connector.install_state)}>
                        {connector.install_state}
                      </Badge>
                    </div>
                  </div>

                  <div className="stack">
                    {!isVerified && !isLockedByPolicy ? (
                      <Banner variant="warning" role="status">
                        <ShieldAlert size={14} aria-hidden="true" />{" "}
                        <FormattedMessage
                          id="connectors.unverifiedWarning"
                          defaultMessage="This connector is not verified by Orcinus. Review requested scopes before enabling."
                        />
                      </Banner>
                    ) : null}

                    <div className="cluster">
                      <span>
                        <FormattedMessage
                          id="connectors.permissionsHeading"
                          defaultMessage="Permissions:"
                        />
                      </span>
                      {connector.permissions.length > 0 ? (
                        connector.permissions.map((perm) => (
                          <Badge key={perm} variant="neutral">
                            {perm}
                          </Badge>
                        ))
                      ) : (
                        <span>
                          <FormattedMessage id="connectors.noPermissions" defaultMessage="None" />
                        </span>
                      )}
                    </div>

                    <div className="cluster">
                      {botOptions.length > 0 ? (
                        <Select
                          label={intl.formatMessage({
                            id: "connectors.targetBotLabel",
                            defaultMessage: "Target bot",
                          })}
                          options={botOptions}
                          value={selectedBotId}
                          disabled={isLockedByPolicy}
                          onValueChange={(nextBotId) => {
                            setSelectedBotByConnector((prev) => ({
                              ...prev,
                              [connector.id]: nextBotId,
                            }));
                          }}
                        />
                      ) : (
                        <Input
                          label={intl.formatMessage({
                            id: "connectors.targetBotIdLabel",
                            defaultMessage: "Target bot ID",
                          })}
                          value={manualBotId}
                          disabled={isLockedByPolicy}
                          onChange={(e) => {
                            const val = e.target.value;
                            setManualBotIdByConnector((prev) => ({
                              ...prev,
                              [connector.id]: val,
                            }));
                          }}
                          placeholder="UUID"
                        />
                      )}

                      <Button
                        variant="primary"
                        disabled={effectiveBotId.length === 0 || grantConnectorMutation.isPending}
                        {...(isLockedByPolicy ? { policyLock: marketplaceLock } : {})}
                        onClick={() => {
                          if (isLockedByPolicy || effectiveBotId.length === 0) {
                            return;
                          }
                          grantConnectorMutation.mutate({
                            connector,
                            botId: effectiveBotId,
                            botName: matchedBot?.name ?? effectiveBotId,
                          });
                        }}
                      >
                        <Plug size={14} aria-hidden="true" />
                        <FormattedMessage
                          id="connectors.grantAccess"
                          defaultMessage="Grant access"
                        />
                      </Button>
                    </div>

                    {isLockedByPolicy ? <PolicyLockIndicator lock={marketplaceLock} /> : null}
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </Card>

      <Card
        as="section"
        title={intl.formatMessage({
          id: "connectors.grantsTitle",
          defaultMessage: "Connector grants",
        })}
      >
        {trackedGrants.length === 0 ? (
          <p>
            <FormattedMessage
              id="connectors.noSessionGrants"
              defaultMessage="No connector grants issued in this session."
            />
          </p>
        ) : (
          <div className="stack">
            {trackedGrants.map(({ grant, connectorId, botName }) => (
              <div key={grant.id} className="ui-switch-row">
                <div>
                  <strong>{connectorId}</strong> — {botName} ({grant.id})
                  <p className="ui-field__hint">
                    <FormattedMessage
                      id="connectors.grantedToolsSummary"
                      defaultMessage="Tools: {tools} • Granted at {timestamp}"
                      values={{
                        tools: grant.tools_allowed.join(", ") || "none",
                        timestamp: formatExplicitTimestamp(grant.created_at, timeZone, intl.locale),
                      }}
                    />
                  </p>
                </div>
                <Button
                  variant="danger"
                  size="sm"
                  onClick={() => {
                    setPendingRevocation({
                      connectorRecordId: grant.install_id,
                      connectorId,
                      grantId: grant.id,
                      botLabel: botName,
                    });
                  }}
                >
                  <FormattedMessage id="connectors.revokeAccess" defaultMessage="Revoke access" />
                </Button>
              </div>
            ))}
          </div>
        )}
      </Card>

      <ConfirmDialog
        open={pendingRevocation !== null}
        onOpenChange={(open) => {
          if (!open) {
            setPendingRevocation(null);
          }
        }}
        title={intl.formatMessage({
          id: "connectors.confirmRevokeTitle",
          defaultMessage: "Revoke connector grant?",
        })}
        description={
          pendingRevocation
            ? intl.formatMessage(
                {
                  id: "connectors.confirmRevokeDescription",
                  defaultMessage:
                    "Revoke connector {connectorId} access for {botLabel} (grant {grantId})?",
                },
                {
                  connectorId: pendingRevocation.connectorId,
                  botLabel: pendingRevocation.botLabel,
                  grantId: pendingRevocation.grantId,
                },
              )
            : ""
        }
        confirmVariant="danger"
        isConfirming={revokeGrantMutation.isPending}
        onConfirm={() => {
          if (pendingRevocation) {
            revokeGrantMutation.mutate(pendingRevocation);
          }
        }}
      />
    </main>
  );
}
