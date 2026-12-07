import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import {
  Banner,
  Button,
  Card,
  Select,
  Switch,
  type EnterprisePolicyLock,
  type SelectOption,
} from "../../components/ui";
import { formatExplicitTimestamp } from "../../i18n";
import { useOrcinusApp, type UiDensity } from "../../state/sessionStore";
import { THEMES, isThemeName, type ThemeName } from "../../tokens/themes";

const SUPPORTED_TIMEZONES = [
  "UTC",
  "Europe/Berlin",
  "Europe/London",
  "America/New_York",
  "America/Chicago",
  "America/Los_Angeles",
  "Asia/Kolkata",
  "Asia/Tokyo",
  "Australia/Sydney",
] as const;

interface SurfaceTogglesState {
  readonly local_pc_enabled: boolean;
  readonly chrome_ext_enabled: boolean;
  readonly cloud_stt_enabled: boolean;
  readonly require_verified_marketplace: boolean;
}

function createEnterprisePolicyLock(reason: string, policyId: string): EnterprisePolicyLock {
  return {
    policyName: "EnterprisePolicyLock",
    policyId,
    reason,
  };
}

export function SettingsView(): React.ReactElement {
  const intl = useIntl();
  const {
    session,
    theme,
    setTheme,
    density,
    setDensity,
    timeZone,
    setTimeZone,
    policyLock,
    refreshPolicyLock,
  } = useOrcinusApp();

  const [isRefreshingPolicy, setIsRefreshingPolicy] = React.useState(false);
  const [surfaceState, setSurfaceState] = React.useState<SurfaceTogglesState>(() => ({
    local_pc_enabled: policyLock?.settings.local_pc_enabled ?? false,
    chrome_ext_enabled: policyLock?.settings.chrome_ext_enabled ?? false,
    cloud_stt_enabled: policyLock?.settings.cloud_stt_enabled ?? false,
    require_verified_marketplace: policyLock?.lock.require_verified_marketplace ?? false,
  }));

  React.useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.setAttribute("data-density", density);
    }
  }, [density]);

  React.useEffect(() => {
    if (policyLock !== null) {
      setSurfaceState({
        local_pc_enabled: policyLock.lock.disable_local_pc
          ? false
          : policyLock.settings.local_pc_enabled,
        chrome_ext_enabled: policyLock.lock.disable_chrome_ext
          ? false
          : policyLock.settings.chrome_ext_enabled,
        cloud_stt_enabled: policyLock.lock.disable_cloud_stt
          ? false
          : policyLock.settings.cloud_stt_enabled,
        require_verified_marketplace: policyLock.lock.require_verified_marketplace,
      });
    }
  }, [policyLock]);

  React.useEffect(() => {
    if (policyLock === null && session?.authenticated) {
      void refreshPolicyLock();
    }
  }, [policyLock, refreshPolicyLock, session?.authenticated]);

  const themeOptions: readonly SelectOption[] = React.useMemo(
    () =>
      THEMES.map((id: ThemeName) => {
        const label =
          id === "light"
            ? intl.formatMessage({ id: "common.themeLight" })
            : id === "dark"
              ? intl.formatMessage({ id: "common.themeDark" })
              : intl.formatMessage({ id: "common.themeHighContrast" });
        return { value: id, label };
      }),
    [intl],
  );

  const densityOptions: readonly SelectOption[] = React.useMemo(
    () => [
      {
        value: "comfortable",
        label: intl.formatMessage({
          id: "settings.densityComfortable",
          defaultMessage: "Comfortable",
        }),
      },
      {
        value: "compact",
        label: intl.formatMessage({
          id: "settings.densityCompact",
          defaultMessage: "Compact",
        }),
      },
    ],
    [intl],
  );

  const timeZoneOptions: readonly SelectOption[] = React.useMemo(() => {
    const zones = new Set<string>(SUPPORTED_TIMEZONES);
    zones.add(timeZone);
    return Array.from(zones).map((zone) => ({
      value: zone,
      label: zone,
    }));
  }, [timeZone]);

  const previewTimestamp = React.useMemo(() => {
    return formatExplicitTimestamp("2026-12-07T10:30:00Z", timeZone);
  }, [timeZone]);

  const handleRefreshPolicy = async (): Promise<void> => {
    setIsRefreshingPolicy(true);
    try {
      await refreshPolicyLock();
    } finally {
      setIsRefreshingPolicy(false);
    }
  };

  const lock = policyLock?.lock;

  const localPcLock = lock?.disable_local_pc
    ? createEnterprisePolicyLock(
        intl.formatMessage({
          id: "settings.policyLock.disableLocalPc",
          defaultMessage: "Local PC automation is disabled by server-enforced enterprise policy.",
        }),
        "disable_local_pc",
      )
    : undefined;

  const chromeExtLock = lock?.disable_chrome_ext
    ? createEnterprisePolicyLock(
        intl.formatMessage({
          id: "settings.policyLock.disableChromeExt",
          defaultMessage:
            "Chrome extension bridge is disabled by server-enforced enterprise policy.",
        }),
        "disable_chrome_ext",
      )
    : undefined;

  const cloudSttLock = lock?.disable_cloud_stt
    ? createEnterprisePolicyLock(
        intl.formatMessage({
          id: "settings.policyLock.disableCloudStt",
          defaultMessage: "Cloud speech-to-text is disabled by server-enforced enterprise policy.",
        }),
        "disable_cloud_stt",
      )
    : undefined;

  const verifiedMarketplaceLock = lock?.require_verified_marketplace
    ? createEnterprisePolicyLock(
        intl.formatMessage({
          id: "settings.policyLock.requireVerifiedMarketplace",
          defaultMessage:
            "Verified-only connector marketplace is required by server-enforced enterprise policy.",
        }),
        "require_verified_marketplace",
      )
    : undefined;

  const hasAnyLock = Boolean(
    localPcLock || chromeExtLock || cloudSttLock || verifiedMarketplaceLock,
  );

  return (
    <div className="stack">
      <header className="stack">
        <h1>
          <FormattedMessage id="nav.settings" />
        </h1>
      </header>

      <Card
        title={intl.formatMessage({
          id: "settings.appearanceTitle",
          defaultMessage: "Display & localization preferences",
        })}
        description={intl.formatMessage({
          id: "settings.appearanceDescription",
          defaultMessage:
            "Customize theme contrast, layout density, and explicit timestamp time zone.",
        })}
      >
        <div className="stack">
          <Select
            id="settings-theme-select"
            label={intl.formatMessage({
              id: "settings.themeLabel",
              defaultMessage: "Color theme",
            })}
            options={themeOptions}
            value={theme}
            onValueChange={(nextValue) => {
              if (isThemeName(nextValue)) {
                setTheme(nextValue);
              }
            }}
          />

          <Select
            id="settings-density-select"
            label={intl.formatMessage({
              id: "settings.densityLabel",
              defaultMessage: "Layout density",
            })}
            options={densityOptions}
            value={density}
            onValueChange={(nextValue) => {
              const nextDensity: UiDensity = nextValue === "compact" ? "compact" : "comfortable";
              setDensity(nextDensity);
            }}
          />

          <Select
            id="settings-timezone-select"
            label={intl.formatMessage({
              id: "settings.timeZoneLabel",
              defaultMessage: "Explicit time zone",
            })}
            hint={intl.formatMessage({
              id: "settings.timeZoneHint",
              defaultMessage:
                "All audit, approval, and session timestamps render with explicit time zone abbreviations.",
            })}
            options={timeZoneOptions}
            value={timeZone}
            onValueChange={(nextValue) => {
              setTimeZone(nextValue);
            }}
          />

          <p data-testid="timezone-preview">
            <FormattedMessage
              id="settings.timeZonePreview"
              defaultMessage="Timestamp preview: {timestamp}"
              values={{ timestamp: previewTimestamp }}
            />
          </p>
        </div>
      </Card>

      <Card
        title={intl.formatMessage({
          id: "settings.policySectionTitle",
          defaultMessage: "Surface capabilities & enterprise policy locks",
        })}
        description={intl.formatMessage({
          id: "settings.policySectionDescription",
          defaultMessage:
            "Server-enforced enterprise policies lock restricted capabilities. Disabling controls in the UI is informational and enforced by the backend.",
        })}
        headerActions={
          <Button
            variant="secondary"
            size="sm"
            disabled={isRefreshingPolicy}
            onClick={() => {
              void handleRefreshPolicy();
            }}
          >
            <FormattedMessage id="settings.refreshPolicyLock" defaultMessage="Refresh policy" />
          </Button>
        }
      >
        <div className="stack">
          {hasAnyLock ? (
            <Banner
              variant="info"
              role="status"
              title={<FormattedMessage id="policy.lockedByOrg" />}
            >
              <FormattedMessage
                id="settings.policyActiveNotice"
                defaultMessage="One or more surface controls are locked by EnterprisePolicyLock."
              />
            </Banner>
          ) : null}

          {policyLock === null ? (
            <Banner
              variant="info"
              role="status"
              title={intl.formatMessage({
                id: "settings.policyUnavailable",
                defaultMessage: "Policy lock state not loaded yet.",
              })}
            />
          ) : null}

          <Switch
            id="policy-toggle-local-pc"
            label={intl.formatMessage({
              id: "settings.localPcLabel",
              defaultMessage: "Local PC surface",
            })}
            description={intl.formatMessage({
              id: "settings.localPcDescription",
              defaultMessage: "Allow local desktop automation surface when permitted by policy.",
            })}
            checked={localPcLock ? false : surfaceState.local_pc_enabled}
            disabled={Boolean(localPcLock)}
            {...(localPcLock ? { policyLock: localPcLock } : {})}
            onCheckedChange={(checked) => {
              if (!localPcLock) {
                setSurfaceState((prev) => ({ ...prev, local_pc_enabled: checked }));
              }
            }}
          />

          <Switch
            id="policy-toggle-chrome-ext"
            label={intl.formatMessage({
              id: "settings.chromeExtLabel",
              defaultMessage: "Chrome extension bridge",
            })}
            description={intl.formatMessage({
              id: "settings.chromeExtDescription",
              defaultMessage: "Allow browser extension bridge connections.",
            })}
            checked={chromeExtLock ? false : surfaceState.chrome_ext_enabled}
            disabled={Boolean(chromeExtLock)}
            {...(chromeExtLock ? { policyLock: chromeExtLock } : {})}
            onCheckedChange={(checked) => {
              if (!chromeExtLock) {
                setSurfaceState((prev) => ({ ...prev, chrome_ext_enabled: checked }));
              }
            }}
          />

          <Switch
            id="policy-toggle-cloud-stt"
            label={intl.formatMessage({
              id: "settings.cloudSttLabel",
              defaultMessage: "Cloud speech-to-text",
            })}
            description={intl.formatMessage({
              id: "settings.cloudSttDescription",
              defaultMessage: "Allow cloud voice transcription before inserting drafts.",
            })}
            checked={cloudSttLock ? false : surfaceState.cloud_stt_enabled}
            disabled={Boolean(cloudSttLock)}
            {...(cloudSttLock ? { policyLock: cloudSttLock } : {})}
            onCheckedChange={(checked) => {
              if (!cloudSttLock) {
                setSurfaceState((prev) => ({ ...prev, cloud_stt_enabled: checked }));
              }
            }}
          />

          <Switch
            id="policy-toggle-verified-marketplace"
            label={intl.formatMessage({
              id: "settings.verifiedMarketplaceLabel",
              defaultMessage: "Require verified marketplace connectors",
            })}
            description={intl.formatMessage({
              id: "settings.verifiedMarketplaceDescription",
              defaultMessage:
                "Block installation of unverified connectors when enforced by enterprise policy.",
            })}
            checked={verifiedMarketplaceLock ? true : surfaceState.require_verified_marketplace}
            disabled={Boolean(verifiedMarketplaceLock)}
            {...(verifiedMarketplaceLock ? { policyLock: verifiedMarketplaceLock } : {})}
            onCheckedChange={(checked) => {
              if (!verifiedMarketplaceLock) {
                setSurfaceState((prev) => ({
                  ...prev,
                  require_verified_marketplace: checked,
                }));
              }
            }}
          />
        </div>
      </Card>
    </div>
  );
}
