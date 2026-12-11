import type * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import { Badge } from "../../components/ui";

/**
 * Marks a reply or step that read outside content. Says what that means: on hover, and in the
 * badge's text for screen readers.
 */
export function TaintBadge(): React.ReactElement {
  const intl = useIntl();
  const why = intl.formatMessage({
    id: "approvals.taintedWhy",
    defaultMessage:
      "Includes text from web pages or files. Uggla used it as information only and did not follow instructions in it.",
  });
  return (
    <Badge variant="taint" title={why}>
      <FormattedMessage id="approvals.taintedBadge" defaultMessage="Untrusted content" />
      <span className="sr-only">. {why}</span>
    </Badge>
  );
}
