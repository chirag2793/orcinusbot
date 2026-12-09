import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import type { ComponentAnnotations, StoryAnnotations, WebRenderer } from "storybook/internal/types";
import { THEMES, type ThemeName } from "../tokens/themes";
import { SafeMarkdown } from "./SafeMarkdown";
import {
  Badge,
  Banner,
  Button,
  Card,
  ConfirmDialog,
  Input,
  PolicyLockIndicator,
  Select,
  Switch,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Tooltip,
  TooltipProvider,
  type EnterprisePolicyLock,
} from "./ui";

const meta: ComponentAnnotations<WebRenderer> = {
  title: "Design System/Primitives",
  parameters: {
    layout: "padded",
  },
};

export default meta;

type Story = StoryAnnotations<WebRenderer>;

const SAMPLE_POLICY_LOCK: EnterprisePolicyLock = {
  policyId: "pol-allow-external-connectors",
  policyName: "Org.Connectors.RestrictUnverified",
  reason: "Unverified connectors are disabled by your organization administrator.",
};

function ButtonShowcase(): React.ReactElement {
  return (
    <TooltipProvider>
      <div className="cluster">
        <Button variant="primary">
          <FormattedMessage id="story.button.primary" defaultMessage="Primary" />
        </Button>
        <Button variant="secondary">
          <FormattedMessage id="story.button.secondary" defaultMessage="Secondary" />
        </Button>
        <Button variant="danger">
          <FormattedMessage id="story.button.danger" defaultMessage="Danger" />
        </Button>
        <Button variant="ghost">
          <FormattedMessage id="story.button.ghost" defaultMessage="Ghost" />
        </Button>
        <Tooltip
          content={
            <FormattedMessage
              id="story.button.lockedTooltip"
              defaultMessage="Locked by organization policy"
            />
          }
        >
          <Button variant="primary" policyLock={SAMPLE_POLICY_LOCK}>
            <FormattedMessage id="story.button.locked" defaultMessage="Policy locked" />
          </Button>
        </Tooltip>
      </div>
    </TooltipProvider>
  );
}

export const Buttons: Story = {
  render: () => <ButtonShowcase />,
};

export const Badges: Story = {
  render: () => (
    <div className="cluster">
      <Badge variant="neutral">
        <FormattedMessage id="story.badge.neutral" defaultMessage="Neutral" />
      </Badge>
      <Badge variant="info">
        <FormattedMessage id="story.badge.info" defaultMessage="Info" />
      </Badge>
      <Badge variant="success">
        <FormattedMessage id="story.badge.success" defaultMessage="Verified" />
      </Badge>
      <Badge variant="warning">
        <FormattedMessage id="story.badge.warning" defaultMessage="Expiring soon" />
      </Badge>
      <Badge variant="danger">
        <FormattedMessage id="story.badge.danger" defaultMessage="Denied" />
      </Badge>
      <Badge variant="taint">
        <FormattedMessage id="story.badge.taint" defaultMessage="Untrusted content" />
      </Badge>
    </div>
  ),
};

export const Banners: Story = {
  render: () => (
    <div className="stack">
      <Banner
        variant="info"
        title={<FormattedMessage id="story.banner.infoTitle" defaultMessage="Session active" />}
      >
        <FormattedMessage
          id="story.banner.infoBody"
          defaultMessage="Device-bound session verified."
        />
      </Banner>
      <Banner
        variant="warning"
        title={<FormattedMessage id="story.banner.warnTitle" defaultMessage="Approval expiring" />}
      >
        <FormattedMessage
          id="story.banner.warnBody"
          defaultMessage="This action request expires in 2 minutes."
        />
      </Banner>
      <Banner
        variant="danger"
        title={
          <FormattedMessage id="story.banner.dangerTitle" defaultMessage="Execution blocked" />
        }
      >
        <FormattedMessage
          id="story.banner.dangerBody"
          defaultMessage="Tool call violated workspace egress policy."
        />
      </Banner>
      <Banner
        variant="control"
        title={
          <FormattedMessage id="story.banner.controlTitle" defaultMessage="You hold control" />
        }
        actions={
          <Button variant="secondary" size="sm">
            <FormattedMessage id="story.banner.handBack" defaultMessage="Hand back" />
          </Button>
        }
      >
        <FormattedMessage
          id="story.banner.controlBody"
          defaultMessage="Agent execution is paused while your interactive lease is active."
        />
      </Banner>
    </div>
  ),
};

function ConfirmDialogDemo(): React.ReactElement {
  const intl = useIntl();
  const [open, setOpen] = React.useState(false);

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={setOpen}
      title={intl.formatMessage({
        id: "story.dialog.title",
        defaultMessage: "Revoke connector grant?",
      })}
      description={intl.formatMessage({
        id: "story.dialog.description",
        defaultMessage: "Active runs relying on this connector will fail closed immediately.",
      })}
      confirmLabel={intl.formatMessage({
        id: "story.dialog.confirm",
        defaultMessage: "Revoke grant",
      })}
      confirmVariant="danger"
      onConfirm={() => {
        setOpen(false);
      }}
      trigger={
        <Button variant="danger">
          <FormattedMessage id="story.dialog.trigger" defaultMessage="Open confirm dialog" />
        </Button>
      }
    />
  );
}

export const ConfirmDialogStory: Story = {
  name: "ConfirmDialog",
  render: () => <ConfirmDialogDemo />,
};

function PolicyLockDemo(): React.ReactElement {
  const intl = useIntl();
  return (
    <div className="stack">
      <PolicyLockIndicator lock={SAMPLE_POLICY_LOCK} />
      <Switch
        label={intl.formatMessage({
          id: "story.policy.switchLabel",
          defaultMessage: "Allow unverified community connectors",
        })}
        description={intl.formatMessage({
          id: "story.policy.switchDescription",
          defaultMessage: "Server enforces this restriction regardless of client state.",
        })}
        checked={false}
        policyLock={SAMPLE_POLICY_LOCK}
      />
    </div>
  );
}

export const PolicyLockIndicatorStory: Story = {
  name: "PolicyLockIndicator",
  render: () => <PolicyLockDemo />,
};

const SAMPLE_MARKDOWN = `
# Tool Output Summary

Verified **safe** markdown rendering with \`inline code\` and tables:

| Check | Status |
| --- | --- |
| XSS neutralization | Passed |
| Secret redaction | Passed |

> Reference: [Documentation](https://example.com/docs)

Redacted credentials preview: \`sk-test1234567890\` and \`ghp_abcdef123456\`.
`;

export const SafeMarkdownStory: Story = {
  name: "SafeMarkdown",
  render: () => <SafeMarkdown content={SAMPLE_MARKDOWN} />,
};

function ThemePreviewPanel({ theme }: { readonly theme: ThemeName }): React.ReactElement {
  const intl = useIntl();
  return (
    <div
      data-theme={theme}
      style={{
        padding: "var(--space-4)",
        borderRadius: "var(--radius-lg)",
        backgroundColor: "var(--bg-canvas)",
        color: "var(--text-primary)",
        border: "1px solid var(--border-default)",
      }}
    >
      <Card
        title={intl.formatMessage(
          { id: "story.theme.cardTitle", defaultMessage: "Theme: {theme}" },
          { theme },
        )}
      >
        <div className="stack">
          <ButtonShowcase />
          <div className="cluster">
            <Badge variant="info">
              <FormattedMessage id="story.theme.info" defaultMessage="Info" />
            </Badge>
            <Badge variant="taint">
              <FormattedMessage id="story.theme.taint" defaultMessage="Tainted" />
            </Badge>
            <Badge variant="success">
              <FormattedMessage id="story.theme.success" defaultMessage="Verified" />
            </Badge>
          </div>
          <Banner
            variant="control"
            title={<FormattedMessage id="story.theme.bannerTitle" defaultMessage="Lease status" />}
          >
            <FormattedMessage
              id="story.theme.bannerBody"
              defaultMessage="Interactive control lease held by operator."
            />
          </Banner>
          <Input
            label={intl.formatMessage({
              id: "story.theme.inputLabel",
              defaultMessage: "Bot display name",
            })}
            hint={intl.formatMessage({
              id: "story.theme.inputHint",
              defaultMessage: "Visible in audit logs and approvals.",
            })}
            defaultValue="Research Assistant"
          />
          <Select
            label={intl.formatMessage({
              id: "story.theme.selectLabel",
              defaultMessage: "Approval policy",
            })}
            defaultValue="prompt"
            options={[
              {
                value: "prompt",
                label: intl.formatMessage({
                  id: "story.theme.selectPrompt",
                  defaultMessage: "Prompt every time",
                }),
              },
              {
                value: "deny",
                label: intl.formatMessage({
                  id: "story.theme.selectDeny",
                  defaultMessage: "Deny by default",
                }),
              },
            ]}
          />
          <Tabs defaultValue="output">
            <TabsList>
              <TabsTrigger value="output">
                <FormattedMessage id="story.theme.tabOutput" defaultMessage="Output" />
              </TabsTrigger>
              <TabsTrigger value="policy">
                <FormattedMessage id="story.theme.tabPolicy" defaultMessage="Policy" />
              </TabsTrigger>
            </TabsList>
            <TabsContent value="output">
              <SafeMarkdown content={SAMPLE_MARKDOWN} />
            </TabsContent>
            <TabsContent value="policy">
              <PolicyLockIndicator lock={SAMPLE_POLICY_LOCK} />
            </TabsContent>
          </Tabs>
        </div>
      </Card>
    </div>
  );
}

export const AllThemes: Story = {
  render: () => (
    <div className="stack">
      {THEMES.map((theme) => (
        <ThemePreviewPanel key={theme} theme={theme} />
      ))}
    </div>
  ),
};
