import type { components } from "./generated/schema";

type Schemas = components["schemas"];

export type Edition = Schemas["Edition"];
export type HealthResponse = Schemas["HealthResponse"];
export type ApiErrorBody = Schemas["ApiErrorBody"];

export type UiSession = Schemas["UiSession"];
export type OidcStartReq = Schemas["OidcStartReq"];
export type OidcStartResp = Schemas["OidcStartResp"];
export type LocalLoginReq = Schemas["LocalLoginReq"];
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
export type GrantConnectorReq = Schemas["GrantConnectorReq"];
export type ConnectorGrantView = Schemas["ConnectorGrantView"];

export type EnterprisePolicyLock = Schemas["EnterprisePolicyLock"];
export type LocalSurfaceSettings = Schemas["LocalSurfaceSettings"];
export type PolicyLockState = Schemas["PolicyLockState"];

/** Mirrors `crates/orcinus-agent/src/ws.rs::WsClientFrame`. */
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
 * Mirrors `crates/orcinus-agent/src/context.rs::AgentEvent`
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

/** Mirrors `crates/orcinus-agent/src/ws.rs::WsServerFrame` (`#[serde(flatten)]` on `event`). */
export type WsServerFrame = {
  event_seq: number;
  session_id: string;
} & AgentEvent;

/** Mirrors `crates/orcinus-sandbox/src/stream.rs::StreamClientMessage`. */
export type StreamClientMessage =
  | { type: "ping" }
  | { type: "pointer"; x: number; y: number; button: number }
  | { type: "key"; key: string; pressed: boolean }
  | { type: "terminal_input"; session_id: string; data: number[] }
  | { type: "close" };

/** Mirrors `crates/orcinus-sandbox/src/stream.rs::StreamServerMessage`. */
export type StreamServerMessage =
  | { type: "pong" }
  | { type: "screen_png"; png: number[] }
  | { type: "terminal_output"; session_id: string; data: number[] }
  | { type: "error"; message: string };
