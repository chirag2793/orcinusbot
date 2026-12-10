import type * as React from "react";
import { Plug, Sparkles } from "lucide-react";
import {
  siCalendly,
  siDiscord,
  siDuckduckgo,
  siFigma,
  siGithub,
  siGmail,
  siGooglecalendar,
  siGooglemeet,
  siLinear,
  siNotion,
} from "simple-icons";

export const CONNECTOR_CATEGORIES = [
  "Mail & Calendar",
  "Meetings",
  "Productivity",
  "Developer tools",
  "Messaging",
  "Design & Creative",
  "Multimodal",
  "Web search",
] as const;

export type ConnectorCategory = (typeof CONNECTOR_CATEGORIES)[number];

export interface ConnectorInfo {
  readonly name: string;
  readonly description: string;
  readonly category: ConnectorCategory;
}

/** Display details for the connectors that ship with Orcinus, keyed by connector id. */
const KNOWN: Readonly<Record<string, ConnectorInfo>> = {
  gmail: {
    name: "Gmail",
    description: "Search, read, draft, and manage email.",
    category: "Mail & Calendar",
  },
  "google-calendar": {
    name: "Google Calendar",
    description: "Search events and schedule meetings.",
    category: "Mail & Calendar",
  },
  notion: {
    name: "Notion",
    description: "Search Notion pages and databases, create and update content.",
    category: "Productivity",
  },
  slack: {
    name: "Slack",
    description: "Read channels and send messages in your workspace.",
    category: "Messaging",
  },
  granola: {
    name: "Granola",
    description: "Your meetings and notes in your workflow.",
    category: "Meetings",
  },
  calendly: {
    name: "Calendly",
    description: "Look up event types and scheduled meetings.",
    category: "Mail & Calendar",
  },
  outlook: {
    name: "Outlook",
    description: "Read and send mail, and manage your calendar.",
    category: "Mail & Calendar",
  },
  discord: {
    name: "Discord",
    description: "Read channels, send messages and react in your servers.",
    category: "Messaging",
  },
  meet: {
    name: "Google Meet",
    description: "Create meetings and look up their links.",
    category: "Meetings",
  },
  github: {
    name: "GitHub",
    description: "Issues, pull requests and code across your repositories.",
    category: "Developer tools",
  },
  linear: {
    name: "Linear",
    description: "Find, create and update issues and projects.",
    category: "Developer tools",
  },
  figma: {
    name: "Figma",
    description: "Read design files, frames and comments.",
    category: "Design & Creative",
  },
  canva: {
    name: "Canva",
    description: "Find and work with your Canva designs.",
    category: "Design & Creative",
  },
  mediagen: {
    name: "Media generation",
    description: "Generate images and other media from a prompt.",
    category: "Multimodal",
  },
  duckduckgo: {
    name: "DuckDuckGo",
    description: "Search the public web (results are untrusted).",
    category: "Web search",
  },
};

function titleCase(id: string): string {
  return id
    .split(/[-_\s]+/)
    .filter((part) => part.length > 0)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ");
}

export function connectorInfo(connectorId: string): ConnectorInfo {
  return (
    KNOWN[connectorId] ?? {
      name: titleCase(connectorId),
      description: "Community connector.",
      category: "Developer tools",
    }
  );
}

interface SimpleIcon {
  readonly path: string;
  readonly hex: string;
}

const SIMPLE: Readonly<Record<string, SimpleIcon>> = {
  gmail: siGmail,
  "google-calendar": siGooglecalendar,
  notion: siNotion,
  calendly: siCalendly,
  discord: siDiscord,
  meet: siGooglemeet,
  github: siGithub,
  linear: siLinear,
  figma: siFigma,
  duckduckgo: siDuckduckgo,
};

const SLACK_PATHS: readonly (readonly [string, string])[] = [
  [
    "#E01E5A",
    "M5.042 15.165a2.528 2.528 0 0 1-2.52 2.523A2.528 2.528 0 0 1 0 15.165a2.527 2.527 0 0 1 2.522-2.52h2.52v2.52zM6.313 15.165a2.527 2.527 0 0 1 2.521-2.52 2.527 2.527 0 0 1 2.521 2.52v6.313A2.528 2.528 0 0 1 8.834 24a2.528 2.528 0 0 1-2.521-2.522v-6.313z",
  ],
  [
    "#36C5F0",
    "M8.834 5.042a2.528 2.528 0 0 1-2.521-2.52A2.528 2.528 0 0 1 8.834 0a2.528 2.528 0 0 1 2.521 2.522v2.52H8.834zM8.834 6.313a2.528 2.528 0 0 1 2.521 2.521 2.528 2.528 0 0 1-2.521 2.521H2.522A2.528 2.528 0 0 1 0 8.834a2.528 2.528 0 0 1 2.522-2.521h6.312z",
  ],
  [
    "#2EB67D",
    "M18.956 8.834a2.528 2.528 0 0 1 2.522-2.521A2.528 2.528 0 0 1 24 8.834a2.528 2.528 0 0 1-2.522 2.521h-2.522V8.834zM17.688 8.834a2.528 2.528 0 0 1-2.523 2.521 2.527 2.527 0 0 1-2.52-2.521V2.522A2.527 2.527 0 0 1 15.165 0a2.528 2.528 0 0 1 2.523 2.522v6.312z",
  ],
  [
    "#ECB22E",
    "M15.165 18.956a2.528 2.528 0 0 1 2.523 2.522A2.528 2.528 0 0 1 15.165 24a2.527 2.527 0 0 1-2.52-2.522v-2.522h2.52zM15.165 17.688a2.527 2.527 0 0 1-2.52-2.523 2.526 2.526 0 0 1 2.52-2.52h6.313A2.527 2.527 0 0 1 24 15.165a2.528 2.528 0 0 1-2.522 2.523h-6.313z",
  ],
];

/** Brands that simple-icons does not carry, drawn as simple marks in their brand colours. */
function drawnLogo(connectorId: string, px: number): React.ReactElement | null {
  switch (connectorId) {
    case "slack":
      return (
        <svg viewBox="0 0 24 24" width={px} height={px} aria-hidden="true">
          {SLACK_PATHS.map(([fill, d]) => (
            <path key={fill} d={d} fill={fill} />
          ))}
        </svg>
      );
    case "canva":
      return (
        <svg viewBox="0 0 24 24" width={px} height={px} aria-hidden="true">
          <defs>
            <linearGradient id="canva-g" x1="0" y1="1" x2="1" y2="0">
              <stop offset="0" stopColor="#00C4CC" />
              <stop offset="1" stopColor="#7D2AE8" />
            </linearGradient>
          </defs>
          <circle cx="12" cy="12" r="12" fill="url(#canva-g)" />
          <path
            d="M15.6 15.4c-.9 1.4-2.2 2.2-3.7 2.2-2.3 0-3.9-1.8-3.9-4.3 0-2.8 1.9-5 4.3-5 1.3 0 2.2.7 2.6 1.6"
            fill="none"
            stroke="#fff"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
        </svg>
      );
    case "outlook":
      return (
        <svg viewBox="0 0 24 24" width={px} height={px} aria-hidden="true">
          <rect x="1" y="3" width="22" height="18" rx="3" fill="#0A64AD" />
          <ellipse cx="9.5" cy="12" rx="4" ry="4.6" fill="none" stroke="#fff" strokeWidth="2" />
          <path d="M15 8.5h6M15 12h6M15 15.5h6" stroke="#7FC1F2" strokeWidth="1.6" />
        </svg>
      );
    case "granola":
      return (
        <svg viewBox="0 0 24 24" width={px} height={px} aria-hidden="true">
          <circle cx="12" cy="12" r="12" fill="#B9CC3A" />
          <path
            d="M12 5.5a6.5 6.5 0 1 0 6.5 6.5c0-2.5-1.9-4.2-4-4.2-1.9 0-3.3 1.3-3.3 3 0 1.4 1 2.4 2.2 2.4"
            fill="none"
            stroke="#1E3A12"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
        </svg>
      );
    default:
      return null;
  }
}

export interface ConnectorLogoProps {
  readonly connectorId: string;
  readonly size?: number;
}

/** A connector's brand mark on a light tile. Unknown connectors get a plug icon. */
export function ConnectorLogo({ connectorId, size = 40 }: ConnectorLogoProps): React.ReactElement {
  const simple = SIMPLE[connectorId];
  const inner = size * 0.56;
  const drawn = drawnLogo(connectorId, inner);
  let mark: React.ReactElement;
  if (drawn) {
    mark = drawn;
  } else if (simple) {
    mark = (
      <svg viewBox="0 0 24 24" width={inner} height={inner} aria-hidden="true">
        <path d={simple.path} fill={`#${simple.hex}`} />
      </svg>
    );
  } else if (connectorId === "mediagen") {
    mark = <Sparkles size={inner} color="#7D2AE8" aria-hidden="true" />;
  } else {
    mark = <Plug size={inner} color="#415b6a" aria-hidden="true" />;
  }
  return (
    <span className="connector-logo" style={{ width: size, height: size }} aria-hidden="true">
      {mark}
    </span>
  );
}
