use orcinus_store::RoutineAutonomy;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TriggerSpec {
    Cron { expr: String },
    Webhook { hmac_secret_id: Option<Uuid> },
    Event { subscription_id: Uuid },
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryPolicy {
    pub max: i32,
    pub backoff_s: Vec<u64>,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max: 3,
            backoff_s: vec![30, 120, 600],
        }
    }
}

impl RetryPolicy {
    #[must_use]
    pub fn from_json(val: &serde_json::Value) -> Self {
        serde_json::from_value(val.clone()).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutonomyCheck {
    Proceed,
    AskOwner,
    Deny,
}

/// Enforces `R4` default `supervised` routine autonomy:
/// - `Supervised` always asks on risky steps;
/// - `Autonomous` only allows non-risky, untainted, non-ceiling steps when 003 policy does not deny.
/// - Neither mode may ever override a `003` policy deny or the trust-score ceiling.
#[must_use]
pub const fn evaluate_routine_step_autonomy(
    autonomy: RoutineAutonomy,
    risky_step: bool,
    tainted_run: bool,
    policy_denied: bool,
    above_trust_ceiling: bool,
) -> AutonomyCheck {
    if policy_denied {
        return AutonomyCheck::Deny;
    }
    if tainted_run || above_trust_ceiling {
        return AutonomyCheck::AskOwner;
    }
    match autonomy {
        RoutineAutonomy::Supervised => {
            if risky_step {
                AutonomyCheck::AskOwner
            } else {
                AutonomyCheck::Proceed
            }
        }
        RoutineAutonomy::Autonomous => {
            if risky_step {
                AutonomyCheck::AskOwner
            } else {
                AutonomyCheck::Proceed
            }
        }
    }
}
