import type { components } from "./generated/schema";

type Schemas = components["schemas"];

export type Edition = Schemas["Edition"];
export type HealthResponse = Schemas["HealthResponse"];
export type ApiErrorBody = Schemas["ApiErrorBody"];

export type UiSession = Schemas["UiSession"];
export type OidcStartReq = Schemas["OidcStartReq"];
export type OidcStartResp = Schemas["OidcStartResp"];
export type LocalLoginReq = Schemas["LocalLoginReq"];
export type PasswordLoginReq = Schemas["PasswordLoginReq"];
export type SetupOwnerReq = Schemas["SetupOwnerReq"];
export type PasswordChangeReq = Schemas["PasswordChangeReq"];
export type LogoutResp = Schemas["LogoutResp"];

export type BotState = Schemas["BotState"];
export type BotRecord = Schemas["BotRecord"];
export type CreateBotReq = Schemas["CreateBotReq"];
export type UpdateBotReq = Schemas["UpdateBotReq"];

export type SessionRecord = Schemas["SessionRecord"];
export type CreateSessionReq = Schemas["CreateSessionReq"];

export type MessageRole = Schemas["MessageRole"];
export type MessageView = Schemas["MessageView"];
export type PostMessageReq = Schemas["PostMessageReq"];
export type PostMessageResp = Schemas["PostMessageResp"];

export type RunState = Schemas["RunState"];
export type RunRecord = Schemas["RunRecord"];
export type ActivityStep = Schemas["ActivityStep"];
export type RunActivity = Schemas["RunActivity"];
export type BackgroundTask = Schemas["BackgroundTask"];
export type JobOutput = Schemas["JobOutput"];
export type PauseState = Schemas["PauseState"];
export type RestartState = Schemas["RestartState"];
export type RunProgress = Schemas["RunProgress"];
export type BudgetUse = Schemas["BudgetUse"];
export type JobForecast = Schemas["JobForecast"];
export type SessionMemory = Schemas["SessionMemory"];
export type SearchHit = Schemas["SearchHit"];
export type TimelineEntry = Schemas["TimelineEntry"];
export type PageSummary = Schemas["PageSummary"];
export type PageView = Schemas["PageView"];

export type ApprovalView = Schemas["ApprovalView"];
export type DecideApprovalReq = Schemas["DecideApprovalReq"];

export type FigureKind = Schemas["FigureKind"];
export type ProviderKind = Schemas["ProviderKind"];
export type TokenUsage = Schemas["TokenUsage"];
export type LabelledFigure = Schemas["LabelledFigure"];
export type UsageSummary = Schemas["UsageSummary"];
export type UsageRecord = Schemas["UsageRecord"];
export type LabelledBudgetView = Schemas["LabelledBudgetView"];
export type UpsertBudgetReq = Schemas["UpsertBudgetReq"];
export type StoredFallbackEntry = Schemas["StoredFallbackEntry"];
export type StoredFallbackChain = Schemas["StoredFallbackChain"];
export type UsageSummaryTotals = Schemas["UsageSummaryTotals"];
export type UsageLimitsView = Schemas["UsageLimitsView"];

/** Metadata-only projection of a Vault secret. Never exposes a plaintext or encrypted value. */
export type SecretMetadataRecord = Schemas["SecretMetadataRecord"];
export type PutSecretReq = Schemas["PutSecretReq"];
export type SecretGrantRecord = Schemas["SecretGrantRecord"];
export type GrantSecretReq = Schemas["GrantSecretReq"];

export type RequestErasureBody = Schemas["RequestErasureBody"];
export type ErasureReceipt = Schemas["ErasureReceipt"];

export type ControlLeaseRecord = Schemas["ControlLeaseRecord"];
export type AcquireLeaseReq = Schemas["AcquireLeaseReq"];

export type RoutineTriggerKind = Schemas["RoutineTriggerKind"];
export type RoutineView = Schemas["RoutineView"];
export type ToggleRoutineReq = Schemas["ToggleRoutineReq"];
export type RoutineRunState = Schemas["RoutineRunState"];
export type RoutineRunView = Schemas["RoutineRunView"];
export type RoutineReceiptView = Schemas["RoutineReceiptView"];

export type ConnectorTrust = Schemas["ConnectorTrust"];
export type ConnectorInstallState = Schemas["ConnectorInstallState"];
export type ConnectorReviewStatus = Schemas["ConnectorReviewStatus"];
export type ConnectorListingView = Schemas["ConnectorListingView"];
export type ModelsView = Schemas["ModelsView"];
export type ModelInfo = Schemas["ModelInfo"];
export type OAuthStartReq = Schemas["OAuthStartReq"];
export type OAuthStartResp = Schemas["OAuthStartResp"];
export type GrantConnectorReq = Schemas["GrantConnectorReq"];
export type ConnectorGrantView = Schemas["ConnectorGrantView"];

export type EnterprisePolicyLock = Schemas["EnterprisePolicyLock"];
export type LocalSurfaceSettings = Schemas["LocalSurfaceSettings"];
export type PolicyLockState = Schemas["PolicyLockState"];

/** Mirrors `crates/uggla-agent/src/ws.rs::WsClientFrame`. */
export type WsClientFrame =
  | { type: "subscribe"; session_id: string; last_seq: number }
  | { type: "message"; session_id: string; content: string }
  | { type: "cancel"; run_id: string }
  | { type: "lease.acquire"; sandbox_id: string }
  | { type: "lease.release"; sandbox_id: string; lease_id: string }
  | { type: "input"; sandbox_id: string; payload: Record<string, unknown> };

export interface AgentEventDeltaPayload {
  run_id: string;
  text: string;
}

export interface AgentEventToolCallPayload {
  run_id: string;
  call_id: string;
  tool: string;
  args_redacted: string;
}

export interface AgentEventToolResultPayload {
  run_id: string;
  call_id: string;
  tool: string;
  summary_redacted: string;
  tainted: boolean;
}

export interface AgentEventRunStatePayload {
  run_id: string;
  state: RunState;
  reason: string | null;
}

export interface AgentEventLeaseStatePayload {
  sandbox_id: string;
  lease_id: string | null;
  holder_subject: string | null;
  expires_at: string | null;
}

export interface AgentEventUsagePayload {
  run_id: string;
  summary: UsageSummary;
}

export interface AgentEventErrorPayload {
  run_id: string;
  message: string;
}

/**
 * Mirrors `crates/uggla-agent/src/context.rs::AgentEvent`
 * (externally tagged serde enum with `snake_case` variant keys).
 */
export type AgentEvent =
  | { delta: AgentEventDeltaPayload }
  | { tool_call: AgentEventToolCallPayload }
  | { tool_result: AgentEventToolResultPayload }
  | { run_state: AgentEventRunStatePayload }
  | { lease_state: AgentEventLeaseStatePayload }
  | { usage: AgentEventUsagePayload }
  | { error: AgentEventErrorPayload };

/** Mirrors `crates/uggla-agent/src/ws.rs::WsServerFrame` (`#[serde(flatten)]` on `event`). */
export type WsServerFrame = {
  event_seq: number;
  session_id: string;
} & AgentEvent;

/** Mirrors `crates/uggla-sandbox/src/stream.rs::StreamClientMessage`. */
export type StreamClientMessage =
  | { type: "ping" }
  | { type: "pointer"; x: number; y: number; button: number }
  | { type: "key"; key: string; pressed: boolean }
  | { type: "scroll"; dx: number; dy: number }
  | { type: "terminal_input"; session_id: string; data: number[] }
  | { type: "close" };

/** Mirrors `crates/uggla-sandbox/src/stream.rs::StreamServerMessage`. */
export type StreamServerMessage =
  | { type: "pong" }
  | { type: "screen_png"; png: number[] }
  | { type: "status_line"; text: string }
  | { type: "terminal_output"; session_id: string; data: number[] }
  | { type: "error"; message: string };

export interface HelpRequestRecord {
  readonly id: string;
  readonly org_id: string;
  readonly run_id: string;
  readonly bot_id: string;
  readonly reason: string;
  readonly state: string;
  readonly resolved_at?: string | null;
  readonly created_at: string;
}

export interface ResolveHelpReq {
  readonly help_request_id?: string;
  readonly accept?: boolean;
}

export interface BotFileRecord {
  readonly id: string;
  readonly org_id: string;
  readonly bot_id: string;
  readonly run_id?: string | null;
  readonly name: string;
  readonly size_bytes: number;
  readonly digest: number[];
  readonly direction: "from_user" | "from_bot" | "FromUser" | "FromBot";
  readonly tainted: boolean;
  readonly created_at: string;
}

export interface UploadBotFileReq {
  readonly filename: string;
  readonly content_base64: string;
  readonly run_id?: string;
}

export interface BotEgressRuleRecord {
  readonly bot_id: string;
  readonly org_id: string;
  readonly suffix: string;
  readonly effect: "allow" | "block";
}

export interface UpsertEgressRuleReq {
  readonly domain_suffix: string;
  readonly effect: "allow" | "block";
}

export type ModelSettingsView = Schemas["ModelSettingsView"];
export type SaveModelReq = Schemas["SaveModelReq"];
export type SaveModelResult = Schemas["SaveModelResult"];
export type ComputerStatus = Schemas["ComputerStatus"];

/** A folder on the person's own computer shared with one bot (spec 011). */
export type LocalPcGrantMode = "read" | "read_write";

export interface LocalPcGrant {
  readonly id: string;
  readonly bot_id: string;
  /** The folder as the server resolved it: the real path, never a link. */
  readonly canonical_root: string;
  readonly mode: LocalPcGrantMode;
  readonly revoked_at: string | null;
  readonly created_at: string;
}

/** Switches the person turns on for the whole install (spec 011). */
export type SurfaceName = "local_pc" | "cloud_stt";

export interface LocalBrowserStatus {
  readonly available: boolean;
  readonly active: boolean;
  readonly expires_at: string | null;
  readonly browser: string | null;
}
